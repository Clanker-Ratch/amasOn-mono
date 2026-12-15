use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    routing::{patch, post},
};
use domain::events::DomainEvent;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ManageShipments, ShipmentStatus, current_user, database_error, details};
use crate::{
    AppState, audit,
    auth::{EmployeeAccess, RequirePermission},
    error::AppError,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/shipments/{id}/status", patch(update))
        .route("/api/v1/shipments/{id}/cancel", post(cancel))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusUpdate {
    status: ShipmentStatus,
    latitude: Option<f64>,
    longitude: Option<f64>,
    comment: Option<String>,
}

impl ShipmentStatus {
    fn allows(self, next: Self) -> bool {
        use ShipmentStatus::*;
        matches!(
            (self, next),
            (Registered, Paid | Cancelled | Incident)
                | (Paid, InWarehouse | Cancelled | Incident)
                | (InWarehouse, Assigned | Cancelled | Incident)
                | (Assigned, OutForDelivery | Cancelled | Incident)
                | (
                    OutForDelivery,
                    Delivered | AtPickupPoint | Cancelled | Incident
                )
                | (AtPickupPoint, Delivered | Cancelled | Incident)
                | (Incident, Cancelled)
        )
    }
}

async fn update(
    State(state): State<AppState>,
    access: RequirePermission<ManageShipments>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<StatusUpdate>, JsonRejection>,
) -> Result<Json<Value>, AppError> {
    let Path(id) = path?;
    let Json(update) =
        body.map_err(|_| AppError::InvalidRequest("Invalid shipment status request".into()))?;
    change(&state, access.employee.user_id, id, update)
        .await
        .map(Json)
}

async fn cancel(
    State(state): State<AppState>,
    access: RequirePermission<ManageShipments>,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Value>, AppError> {
    let Path(id) = path?;
    change(
        &state,
        access.employee.user_id,
        id,
        StatusUpdate {
            status: ShipmentStatus::Cancelled,
            latitude: None,
            longitude: None,
            comment: None,
        },
    )
    .await
    .map(Json)
}

async fn change(
    state: &AppState,
    actor_id: i32,
    id: i32,
    update: StatusUpdate,
) -> Result<Value, AppError> {
    let valid_coordinates = match (update.latitude, update.longitude) {
        (None, None) => true,
        (Some(lat), Some(lon)) => (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon),
        _ => false,
    };
    if !valid_coordinates
        || update
            .comment
            .as_ref()
            .is_some_and(|text| text.chars().count() > 255)
    {
        return Err(AppError::InvalidRequest(
            "Invalid shipment history details".into(),
        ));
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let caller = current_user(&mut tx, actor_id).await?;
    // The shipment row serializes all writers before they choose the next sequence.
    let _: i32 = sqlx::query_scalar("SELECT id FROM DEV_shipment WHERE id=? FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Shipment"))?;
    let (sequence, raw): (i32,String) = sqlx::query_as("SELECT sequence,CAST(status AS CHAR)
        FROM DEV_shipment_status_history WHERE shipment_id=? ORDER BY sequence DESC LIMIT 1 FOR UPDATE")
        .bind(id).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(AppError::NotFound("Shipment history"))?;
    let previous: ShipmentStatus = serde_json::from_value(Value::String(raw))
        .map_err(|_| AppError::Internal("Invalid stored shipment status".into()))?;
    if previous == update.status {
        let result = details(&mut tx, id).await?;
        tx.commit().await.map_err(database_error)?;
        return Ok(result);
    }
    if !previous.allows(update.status) {
        return Err(AppError::Conflict {
            code: "INVALID_SHIPMENT_TRANSITION",
            message: "Shipment cannot move to this status",
        });
    }
    let next_sequence = sequence.checked_add(1).ok_or(AppError::Internal(
        "Shipment history sequence exhausted".into(),
    ))?;
    sqlx::query("UPDATE DEV_shipment SET updated_at=UTC_TIMESTAMP() WHERE id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    sqlx::query("INSERT INTO DEV_shipment_status_history (shipment_id,sequence,status,user_id,latitude,longitude,comment,changed_at)
        VALUES (?,?,?,?,?,?,?,UTC_TIMESTAMP())")
        .bind(id).bind(next_sequence).bind(update.status.value()).bind(caller.id).bind(update.latitude).bind(update.longitude).bind(&update.comment)
        .execute(&mut *tx).await.map_err(database_error)?;
    audit::record(
        &mut tx,
        caller.id,
        "update",
        "shipment",
        id,
        Some(json!({"status":previous.value()})),
        Some(json!({"status":update.status.value()})),
    )
    .await?;
    let result = details(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;

    state.events.publish(
        Some(&caller.email),
        DomainEvent::ShipmentStatusChanged {
            shipment_id: id as u64,
            from: previous.value().into(),
            to: update.status.value().into(),
        },
    );
    if update.status == ShipmentStatus::Cancelled {
        state.events.publish(
            Some(&caller.email),
            DomainEvent::ShipmentCancelled {
                shipment_id: id as u64,
                during_delivery: previous == ShipmentStatus::OutForDelivery,
            },
        );
    }
    Ok(result)
}

pub(super) async fn accounting_summary(
    state: &AppState,
    caller: &EmployeeAccess,
    id: i32,
) -> Result<Value, AppError> {
    // The invoice grant on the shared database belongs to Sales. Use the actual
    // department membership for Accounting's read-only delivery result.
    let accounting: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM DEV_app_user u
        JOIN DEV_department d ON d.id=u.department_id WHERE u.id=? AND u.active=1
          AND u.type IN ('employee','admin') AND LOWER(d.name) IN ('accounting','contabilidad'))",
    )
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    if !accounting {
        return Err(AppError::Forbidden);
    }
    let delivered: bool =
        sqlx::query_scalar("SELECT COALESCE(status='delivered',0) FROM DEV_v_shipment WHERE id=?")
            .bind(id)
            .fetch_optional(&state.database)
            .await
            .map_err(database_error)?
            .ok_or(AppError::NotFound("Shipment"))?;
    Ok(json!({"id":id,"delivered":delivered}))
}
