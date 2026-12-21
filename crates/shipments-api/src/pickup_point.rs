//! The pickup point view (PTO-01): the parcels waiting at the caller's own
//! point and their handover to the recipient by scanning the QR code.
//!
//! The point is always the caller's own, never one the client names. The
//! caller is the employee account of an own point (`pickup_point.user_id`) or
//! a collaborator approved as a pickup point in the directory read model, who
//! works at every active point of its own (`pickup_point.collaborator_id`).

use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::HeaderMap,
};
use domain::{receipt::Receipt, shipment::ShipmentStatus, tables::sql, time::database_to_madrid};
use serde::{Deserialize, Serialize};
use sqlx::MySqlExecutor;

use super::{
    access::{AccessError, AccessState},
    create::actor_email,
    delivery::{self, HandedBy, receipt_error},
    status::{StatusUpdate, move_to},
};

/// The active points of the caller. It binds the caller's ID twice.
const OWN_POINTS: &str = "SELECT p.id FROM {prefix}pickup_point AS p
     WHERE p.active=1 AND (p.user_id=? OR p.collaborator_id IN (
         SELECT c.collaborator_id FROM {prefix}shipment_collaborator AS c
         WHERE c.user_id=? AND c.pickup_point=1))";

type ParcelRow = (i32, String, String, String, Option<String>, Option<String>);

/// A parcel the recipient can collect at the point.
#[derive(Serialize)]
pub(super) struct Parcel {
    id: i32,
    tracking_code: String,
    qr_code: String,
    recipient_name: String,
    recipient_phone: Option<String>,
    /// When it reached the point.
    arrived_at: Option<String>,
}

/// Whether the caller runs at least one active point. Anyone else gets 403.
async fn check_point(executor: impl MySqlExecutor<'_>, user_id: i32) -> Result<(), AccessError> {
    let runs: bool = sqlx::query_scalar(&sql(&format!("SELECT EXISTS({OWN_POINTS})")))
        .bind(user_id)
        .bind(user_id)
        .fetch_one(executor)
        .await
        .map_err(|_| AccessError::Internal)?;
    if runs {
        Ok(())
    } else {
        Err(AccessError::Forbidden)
    }
}

/// The oldest first: they are the ones that have waited longest.
pub(super) async fn parcels(
    State(state): State<AccessState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Parcel>>, AccessError> {
    let user_id = state.point_user(&headers)?;
    check_point(&state.database, user_id).await?;
    let rows: Vec<ParcelRow> = sqlx::query_as(&sql(&format!(
        "SELECT id,tracking_code,qr_code,recipient_name,recipient_phone,CAST(status_changed_at AS CHAR)
         FROM {{prefix}}v_shipment WHERE pickup_point_id IN ({OWN_POINTS}) AND status='at_pickup_point'
         ORDER BY status_changed_at,id",
    )))
    .bind(user_id)
    .bind(user_id)
    .fetch_all(&state.database)
    .await
    .map_err(|_| AccessError::Internal)?;
    rows.into_iter()
        .map(
            |(id, tracking_code, qr_code, recipient_name, recipient_phone, arrived_at)| {
                Ok(Parcel {
                    id,
                    tracking_code,
                    qr_code,
                    recipient_name,
                    recipient_phone,
                    arrived_at: arrived_at
                        .as_deref()
                        .map(database_to_madrid)
                        .transpose()
                        .map_err(|_| AccessError::Internal)?,
                })
            },
        )
        .collect::<Result<_, _>>()
        .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Handover {
    /// Code the point scanned on the parcel.
    qr_code: String,
    /// The receiver's ID and signature (APP-03).
    receipt: Receipt,
}

#[derive(Serialize)]
pub(super) struct HandedOver {
    id: i32,
    tracking_code: String,
    status: &'static str,
}

/// Hands a parcel over to its recipient, who shows a DNI or NIE and signs:
/// the shipment moves to `delivered` and its `delivery` row is written.
pub(super) async fn handover(
    State(state): State<AccessState>,
    headers: HeaderMap,
    body: Result<Json<Handover>, JsonRejection>,
) -> Result<Json<HandedOver>, AccessError> {
    let user_id = state.point_user(&headers)?;
    let Json(request) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid handover request"))?;
    let code = request.qr_code.trim();
    if code.is_empty() || code.chars().count() > 64 {
        return Err(AccessError::InvalidRequest("Invalid QR code"));
    }
    let checked = request.receipt.check().map_err(receipt_error)?;

    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    check_point(&mut *tx, user_id).await?;
    // A parcel of another point answers like an unknown one.
    let (id, tracking_code): (i32, String) = sqlx::query_as(&sql(&format!(
        "SELECT id,tracking_code FROM {{prefix}}shipment WHERE qr_code=? AND pickup_point_id IN ({OWN_POINTS})",
    )))
    .bind(code)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| AccessError::Internal)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let email = actor_email(&mut tx, user_id).await?;
    let delivered = ShipmentStatus::Delivered;
    move_to(&mut tx, user_id, &email, id, &StatusUpdate::to(delivered)).await?;
    delivery::record(&mut tx, user_id, &email, id, HandedBy::PickupPoint, checked).await?;
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok(Json(HandedOver {
        id,
        tracking_code,
        status: delivered.value(),
    }))
}
