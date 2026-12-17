//! The pickup point view (PTO-01): the parcels waiting at the caller's own
//! point and their handover to the recipient by scanning the QR code.
//!
//! Being the user of an active pickup point is what allows these routes: the
//! point is always the caller's own, never one the client names, so a point
//! only ever sees its own parcels.

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlExecutor;

use super::{
    ShipmentStatus, current_user, database_error,
    status::{StatusUpdate, move_to, publish_change},
    wire_time,
};
use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

type ParcelRow = (i32, String, String, String, Option<String>, Option<String>);

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/pickup-point/parcels", get(parcels))
        .route("/api/v1/pickup-point/handover", post(handover))
}

/// A parcel the recipient can collect at the point.
#[derive(Serialize)]
struct Parcel {
    id: i32,
    tracking_code: String,
    qr_code: String,
    recipient_name: String,
    recipient_phone: Option<String>,
    /// When it reached the point.
    arrived_at: Option<String>,
}

/// The active pickup point whose user is the caller. Anyone else gets 403.
async fn own_point(executor: impl MySqlExecutor<'_>, user_id: i32) -> Result<i32, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}pickup_point WHERE user_id=? AND active=1",
    ))
    .bind(user_id)
    .fetch_optional(executor)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Forbidden)
}

/// The oldest first: they are the ones that have waited longest.
async fn parcels(
    State(state): State<AppState>,
    access: EmployeeAccess,
) -> Result<Json<Vec<Parcel>>, AppError> {
    let point = own_point(&state.database, access.user_id).await?;
    let rows: Vec<ParcelRow> = sqlx::query_as(&sql(
        "SELECT id,tracking_code,qr_code,recipient_name,recipient_phone,CAST(status_changed_at AS CHAR)
         FROM {prefix}v_shipment WHERE pickup_point_id=? AND status='at_pickup_point'
         ORDER BY status_changed_at,id",
    ))
    .bind(point)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    rows.into_iter()
        .map(
            |(id, tracking_code, qr_code, recipient_name, recipient_phone, arrived_at)| {
                Ok(Parcel {
                    id,
                    tracking_code,
                    qr_code,
                    recipient_name,
                    recipient_phone,
                    arrived_at: arrived_at.as_deref().map(wire_time).transpose()?,
                })
            },
        )
        .collect::<Result<_, _>>()
        .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handover {
    /// Code the point scanned on the parcel.
    qr_code: String,
}

#[derive(Serialize)]
struct HandedOver {
    id: i32,
    tracking_code: String,
    status: &'static str,
}

/// Hands a parcel over to its recipient: scanning the QR code is the proof
/// (spec, December 17), so the shipment moves to `delivered`. The change goes
/// to the status history and the audit log under the caller. No `delivery`
/// row is written: that table still asks for a signature and an ID.
async fn handover(
    State(state): State<AppState>,
    access: EmployeeAccess,
    body: Result<Json<Handover>, JsonRejection>,
) -> Result<Json<HandedOver>, AppError> {
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid handover request".into()))?;
    let code = request.qr_code.trim();
    if code.is_empty() || code.chars().count() > 64 {
        return Err(AppError::InvalidRequest("Invalid QR code".into()));
    }
    let user_id = access.user_id;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let point = own_point(&mut *tx, user_id).await?;
    // A parcel of another point answers like an unknown one.
    let (id, tracking_code): (i32, String) = sqlx::query_as(&sql(
        "SELECT id,tracking_code FROM {prefix}shipment WHERE qr_code=? AND pickup_point_id=?",
    ))
    .bind(code)
    .bind(point)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let caller = current_user(&mut tx, user_id).await?;
    let delivered = ShipmentStatus::Delivered;
    // `None` is a retry after a lost answer: it was already handed over.
    let previous = move_to(&mut tx, &caller, id, &StatusUpdate::to(delivered)).await?;
    tx.commit().await.map_err(database_error)?;

    if let Some(previous) = previous {
        publish_change(&state, &caller, id, previous, delivered);
    }
    Ok(Json(HandedOver {
        id,
        tracking_code,
        status: delivered.value(),
    }))
}
