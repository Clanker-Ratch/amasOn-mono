use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, mysql::MySqlRow};

use super::{ManageShipments, NewShipment, ShipmentType, current_user, database_error, register};
use crate::{
    AppState,
    auth::{DriverAccess, RequirePermission},
    error::AppError,
    tables::sql,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/shipments/{id}/return", post(create))
        .route("/api/v1/driver/returns", get(waiting_pickups))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewReturn {
    recipient_postal_code: String,
    recipient_city: String,
    recipient_email: Option<String>,
    recipient_phone: Option<String>,
    length_cm: Option<i16>,
    width_cm: Option<i16>,
    height_cm: Option<i16>,
}

async fn create(
    State(state): State<AppState>,
    access: RequirePermission<ManageShipments>,
    path: Result<Path<i32>, PathRejection>,
    payload: Result<Json<NewReturn>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let Path(original_id) = path?;
    let Json(input) =
        payload.map_err(|_| AppError::InvalidRequest("Invalid return request".into()))?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let caller = current_user(&mut tx, access.employee.user_id).await?;
    let original = sqlx::query(&sql("SELECT s.customer_id,s.sender_name,s.sender_address,s.recipient_name,s.recipient_address,
        s.weight_g,s.length_cm,s.width_cm,s.height_cm,s.original_shipment_id IS NOT NULL AS is_return,CAST(r.type AS CHAR) AS parcel_type
        FROM {prefix}shipment s JOIN {prefix}rate r ON r.id=s.rate_id WHERE s.id=? FOR UPDATE"))
        .bind(original_id).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(AppError::NotFound("Shipment"))?;
    let delivered: bool = sqlx::query_scalar(&sql(
        "SELECT COALESCE(status='delivered',0) FROM {prefix}v_shipment WHERE id=?",
    ))
    .bind(original_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if original
        .try_get::<bool, _>("is_return")
        .map_err(database_error)?
        || !delivered
    {
        return Err(AppError::Conflict {
            code: "SHIPMENT_NOT_RETURNABLE",
            message: "Only a delivered original shipment can be returned",
        });
    }
    let active_return: bool =
        sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}v_shipment
        WHERE original_shipment_id=? AND COALESCE(status,'registered')<>'cancelled')"))
        .bind(original_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    if active_return {
        return Err(AppError::Conflict {
            code: "RETURN_ALREADY_EXISTS",
            message: "A return already exists for this shipment",
        });
    }
    let raw: String = original.try_get("parcel_type").map_err(database_error)?;
    let kind: ShipmentType = serde_json::from_value(Value::String(raw))
        .map_err(|_| AppError::Internal("Invalid stored shipment type".into()))?;
    let shipment = NewShipment {
        kind,
        customer_id: original.try_get("customer_id").map_err(database_error)?,
        sender_name: original.try_get("recipient_name").map_err(database_error)?,
        sender_address: original
            .try_get("recipient_address")
            .map_err(database_error)?,
        recipient_name: original.try_get("sender_name").map_err(database_error)?,
        recipient_address: original.try_get("sender_address").map_err(database_error)?,
        weight_grams: original.try_get("weight_g").map_err(database_error)?,
        length_cm: side(&original, "length_cm", input.length_cm)?,
        width_cm: side(&original, "width_cm", input.width_cm)?,
        height_cm: side(&original, "height_cm", input.height_cm)?,
        recipient_city: input.recipient_city,
        recipient_postal_code: input.recipient_postal_code,
        recipient_email: input.recipient_email,
        recipient_phone: input.recipient_phone,
        collect_at_sender: false,
        drop_off_point_id: None,
        delivery_point_id: None,
        sender_postal_code: None,
        sender_city: None,
    };
    shipment.validate()?;
    register(&state, &caller, tx, &shipment, Some(original_id)).await
}

fn side(row: &MySqlRow, column: &str, requested: Option<i16>) -> Result<i16, AppError> {
    let stored: Option<i16> = row.try_get(column).map_err(database_error)?;
    requested.or(stored).ok_or(AppError::InvalidRequest(
        "Missing return parcel dimensions".into(),
    ))
}

#[derive(Serialize)]
struct Pickup {
    id: i32,
    tracking_code: String,
    pickup_address: String,
    pickup_city: String,
    pickup_postal_code: String,
}

async fn waiting_pickups(
    State(state): State<AppState>,
    access: DriverAccess,
) -> Result<Json<Vec<Pickup>>, AppError> {
    let rows = sqlx::query_as::<_,(i32,String,String,String,String)>(
        &sql("SELECT returned.id,returned.tracking_code,original.recipient_address,original.recipient_city,original.recipient_postal_code
         FROM {prefix}route_stop stop JOIN {prefix}route route ON route.id=stop.route_id
         JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
         JOIN {prefix}driver driver ON driver.id=assignment.driver_id
         JOIN {prefix}v_shipment returned ON returned.id=stop.shipment_id
         JOIN {prefix}shipment original ON original.id=returned.original_shipment_id
         WHERE driver.user_id=? AND route.status IN ('confirmed','in_progress')
           AND stop.type='pickup' AND stop.status='pending'
           AND returned.status NOT IN ('delivered','cancelled')
         ORDER BY route.id,stop.stop_order,stop.id"),
    ).bind(access.user_id).fetch_all(&state.database).await.map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, tracking_code, pickup_address, pickup_city, pickup_postal_code)| Pickup {
                    id,
                    tracking_code,
                    pickup_address,
                    pickup_city,
                    pickup_postal_code,
                },
            )
            .collect(),
    ))
}
