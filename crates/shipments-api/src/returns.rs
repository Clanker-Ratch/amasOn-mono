//! Returns of delivered shipments (ENV-05) and the driver's pickups.

use axum::{
    Json,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{HeaderMap, StatusCode},
};
use domain::{
    shipment::{NewShipment, ShipmentType},
    tables::sql,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    access::{AccessError, AccessState},
    create::{actor_email, register},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewReturn {
    recipient_postal_code: String,
    recipient_city: String,
    recipient_email: Option<String>,
    recipient_phone: Option<String>,
    length_cm: Option<i16>,
    width_cm: Option<i16>,
    height_cm: Option<i16>,
}

type OriginalRow = (
    i32,
    String,
    String,
    String,
    String,
    i32,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    bool,
    String,
);

pub(super) async fn create(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    payload: Result<Json<NewReturn>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let Path(original_id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    let Json(input) = payload.map_err(|_| AccessError::InvalidRequest("Invalid return request"))?;
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    let email = actor_email(&mut tx, actor).await?;
    let original: OriginalRow = sqlx::query_as(&sql(
        "SELECT s.customer_id,s.sender_name,s.sender_address,s.recipient_name,s.recipient_address,
                s.weight_g,s.length_cm,s.width_cm,s.height_cm,s.original_shipment_id IS NOT NULL,
                CAST(r.type AS CHAR)
         FROM {prefix}shipment s JOIN {prefix}rate r ON r.id=s.rate_id WHERE s.id=? FOR UPDATE",
    ))
    .bind(original_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| AccessError::Internal)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let (
        customer_id,
        sender_name,
        sender_address,
        recipient_name,
        recipient_address,
        weight_grams,
        length,
        width,
        height,
        is_return,
        kind,
    ) = original;
    let delivered: bool = sqlx::query_scalar(&sql(
        "SELECT COALESCE(status='delivered',0) FROM {prefix}v_shipment WHERE id=?",
    ))
    .bind(original_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AccessError::Internal)?;
    if is_return || !delivered {
        return Err(AccessError::Conflict {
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
        .map_err(|_| AccessError::Internal)?;
    if active_return {
        return Err(AccessError::Conflict {
            code: "RETURN_ALREADY_EXISTS",
            message: "A return already exists for this shipment",
        });
    }
    let kind: ShipmentType =
        serde_json::from_value(Value::String(kind)).map_err(|_| AccessError::Internal)?;
    let side = |requested: Option<i16>, stored: Option<i16>| {
        requested.or(stored).ok_or(AccessError::InvalidRequest(
            "Missing return parcel dimensions",
        ))
    };
    // The return travels back: the original recipient sends it to the sender.
    let shipment = NewShipment {
        kind,
        customer_id,
        sender_name: recipient_name,
        sender_address: recipient_address,
        recipient_name: sender_name,
        recipient_address: sender_address,
        weight_grams,
        length_cm: side(input.length_cm, length)?,
        width_cm: side(input.width_cm, width)?,
        height_cm: side(input.height_cm, height)?,
        recipient_city: input.recipient_city,
        recipient_postal_code: input.recipient_postal_code,
        recipient_email: input.recipient_email,
        recipient_phone: input.recipient_phone,
    };
    shipment
        .validate()
        .map_err(|_| AccessError::InvalidRequest("Invalid shipment details"))?;
    let detail = register(&mut tx, actor, &email, &shipment, Some(original_id)).await?;
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok((StatusCode::CREATED, Json(detail)))
}

#[derive(Serialize)]
pub(super) struct Pickup {
    id: i32,
    tracking_code: String,
    pickup_address: String,
    pickup_city: String,
    pickup_postal_code: String,
}

pub(super) async fn waiting_pickups(
    State(state): State<AccessState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Pickup>>, AccessError> {
    let user_id = state.driver(&headers).await?;
    let rows: Vec<(i32, String, String, String, String)> = sqlx::query_as(&sql(
        "SELECT returned.id,returned.tracking_code,original.recipient_address,original.recipient_city,
                original.recipient_postal_code
         FROM {prefix}route_stop stop JOIN {prefix}route route ON route.id=stop.route_id
         JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
         JOIN {prefix}driver driver ON driver.id=assignment.driver_id
         JOIN {prefix}v_shipment returned ON returned.id=stop.shipment_id
         JOIN {prefix}shipment original ON original.id=returned.original_shipment_id
         WHERE driver.user_id=? AND route.status IN ('confirmed','in_progress')
           AND stop.type='pickup' AND stop.status='pending'
           AND returned.status NOT IN ('delivered','cancelled')
         ORDER BY route.id,stop.stop_order,stop.id",
    ))
    .bind(user_id)
    .fetch_all(&state.database)
    .await
    .map_err(|_| AccessError::Internal)?;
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
