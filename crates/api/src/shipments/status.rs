use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    routing::{patch, post},
};
use domain::events::{DomainEvent, EventEnvelope};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ManageShipments, ShipmentStatus, Tx, current_user, database_error, details};
use crate::{
    AppState, audit,
    auth::{CurrentUser, EmployeeAccess, RequirePermission},
    error::AppError,
    events::EventBus,
    tables::sql,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/shipments/{id}/status", patch(update))
        .route("/api/v1/shipments/{id}/cancel", post(cancel))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StatusUpdate {
    pub(super) status: ShipmentStatus,
    latitude: Option<f64>,
    longitude: Option<f64>,
    comment: Option<String>,
}

impl StatusUpdate {
    /// A change without place or comment.
    pub(super) fn to(status: ShipmentStatus) -> Self {
        Self {
            status,
            latitude: None,
            longitude: None,
            comment: None,
        }
    }

    /// A change with a comment for the status history.
    pub(super) fn to_with_comment(status: ShipmentStatus, comment: &str) -> Self {
        Self {
            comment: Some(comment.to_owned()),
            ..Self::to(status)
        }
    }

    fn comment(&self) -> Option<&str> {
        self.comment
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }
}

impl ShipmentStatus {
    const ALL: [Self; 9] = [
        Self::Registered,
        Self::Paid,
        Self::InWarehouse,
        Self::Assigned,
        Self::OutForDelivery,
        Self::AtPickupPoint,
        Self::Delivered,
        Self::Cancelled,
        Self::Incident,
    ];

    /// The statuses this one can move to, for the web to offer no others.
    pub(super) fn next(self) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|next| self.allows(*next))
            .collect()
    }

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
        StatusUpdate::to(ShipmentStatus::Cancelled),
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
            .comment()
            .is_some_and(|text| text.chars().count() > 255)
        || update
            .comment
            .as_deref()
            .is_some_and(|text| text.chars().any(char::is_control))
    {
        return Err(AppError::InvalidRequest(
            "Invalid shipment history details".into(),
        ));
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let caller = current_user(&mut tx, actor_id).await?;
    let events = move_to(&mut tx, &state.events, &caller, id, &update).await?;
    let result = details(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    for event in events {
        state.events.dispatch(event);
    }
    Ok(result)
}

/// Moves a shipment and stages its events inside the caller's transaction.
/// The caller dispatches them after commit.
pub(super) async fn move_to(
    tx: &mut Tx<'_>,
    events: &EventBus,
    caller: &CurrentUser,
    id: i32,
    update: &StatusUpdate,
) -> Result<Vec<EventEnvelope>, AppError> {
    let order = if matches!(
        update.status,
        ShipmentStatus::InWarehouse
            | ShipmentStatus::Assigned
            | ShipmentStatus::OutForDelivery
            | ShipmentStatus::AtPickupPoint
            | ShipmentStatus::Delivered
    ) {
        crate::orders::lock_shipment_order(tx, id).await?
    } else {
        None
    };
    // The shipment row serializes all writers before they choose the next sequence.
    let _: i32 = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}shipment WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let (sequence, raw): (i32,String) = sqlx::query_as(&sql("SELECT sequence,CAST(status AS CHAR)
        FROM {prefix}shipment_status_history WHERE shipment_id=? ORDER BY sequence DESC LIMIT 1 FOR UPDATE"))
        .bind(id).fetch_optional(&mut **tx).await.map_err(database_error)?.ok_or(AppError::NotFound("Shipment history"))?;
    let previous = ShipmentStatus::from_database(raw)?;
    if previous == update.status {
        return Ok(Vec::new());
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
    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET updated_at=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    sqlx::query(&sql("INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,latitude,longitude,comment,changed_at)
        VALUES (?,?,?,?,?,?,?,UTC_TIMESTAMP())"))
        .bind(id).bind(next_sequence).bind(update.status.value()).bind(caller.id).bind(update.latitude).bind(update.longitude).bind(update.comment())
        .execute(&mut **tx).await.map_err(database_error)?;
    if let Some((order_id, previous)) = order {
        crate::orders::update_shipment_progress(tx, order_id, previous, caller.id).await?;
    }
    audit::record(
        tx,
        caller.id,
        "update",
        "shipment",
        id,
        Some(json!({"status":previous.value()})),
        Some(json!({"status":update.status.value()})),
    )
    .await?;
    let mut staged = vec![
        events
            .stage(
                &mut **tx,
                Some(&caller.email),
                DomainEvent::ShipmentStatusChanged {
                    shipment_id: id as u64,
                    from: previous.value().into(),
                    to: update.status.value().into(),
                },
            )
            .await?,
    ];
    if update.status == ShipmentStatus::Cancelled {
        staged.push(
            events
                .stage(
                    &mut **tx,
                    Some(&caller.email),
                    DomainEvent::ShipmentCancelled {
                        shipment_id: id as u64,
                        during_delivery: previous == ShipmentStatus::OutForDelivery,
                    },
                )
                .await?,
        );
    }
    Ok(staged)
}

pub(super) async fn accounting_summary(
    state: &AppState,
    caller: &EmployeeAccess,
    id: i32,
) -> Result<Value, AppError> {
    if !caller
        .allows(&state.database, "shipments.view_delivery")
        .await?
    {
        return Err(AppError::Forbidden);
    }
    let delivered: bool = sqlx::query_scalar(&sql(
        "SELECT COALESCE(status='delivered',0) FROM {prefix}v_shipment WHERE id=?",
    ))
    .bind(id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    Ok(json!({"id":id,"delivered":delivered}))
}
