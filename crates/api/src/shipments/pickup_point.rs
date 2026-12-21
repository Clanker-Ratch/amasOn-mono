//! The pickup point view (PTO-01): the parcels waiting at the caller's own
//! point and their handover to the recipient by scanning the QR code.
//!
//! Being the user of an active pickup point is what allows these routes: the
//! point is always the caller's own, never one the client names, so a point
//! only ever sees its own parcels. The caller is either the employee account
//! of an own point (`pickup_point.user_id`) or a collaborator approved as a
//! pickup point, who works at every active point of its own
//! (`pickup_point.collaborator_id`).

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlExecutor;

use super::{
    ShipmentStatus, current_user, database_error,
    receipt::{self, HandedBy, Receipt},
    status::{StatusUpdate, move_to},
    wire_time,
};
use crate::{
    AppState,
    auth::{CollaboratorAccess, EmployeeAccess},
    error::AppError,
    tables::sql,
};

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

/// The active points of the caller: the one whose user it is, or those of the
/// collaborator it is, while that collaborator is approved as a pickup point.
/// It binds the caller's id twice.
pub(super) const OWN_POINTS: &str = "SELECT p.id FROM {prefix}pickup_point AS p
     WHERE p.active=1 AND (p.user_id=? OR p.collaborator_id IN (
         SELECT c.id FROM {prefix}v_collaborator AS c WHERE c.user_id=? AND c.is_pickup_point<>0))";

/// The caller's account: an employee or a collaborator. A customer gets 403
/// and a request without a valid token 401.
pub(super) fn point_user(
    employee: Result<EmployeeAccess, AppError>,
    collaborator: Result<CollaboratorAccess, AppError>,
) -> Result<i32, AppError> {
    employee
        .map(|access| access.user_id)
        .or_else(|error| collaborator.map(|access| access.user_id).map_err(|_| error))
}

/// Whether the caller runs at least one active point. Anyone else gets 403.
pub(super) async fn check_point(
    executor: impl MySqlExecutor<'_>,
    user_id: i32,
) -> Result<(), AppError> {
    let runs: bool = sqlx::query_scalar(&sql(&format!("SELECT EXISTS({OWN_POINTS})")))
        .bind(user_id)
        .bind(user_id)
        .fetch_one(executor)
        .await
        .map_err(database_error)?;
    if runs {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

/// The oldest first: they are the ones that have waited longest.
async fn parcels(
    State(state): State<AppState>,
    employee: Result<EmployeeAccess, AppError>,
    collaborator: Result<CollaboratorAccess, AppError>,
) -> Result<Json<Vec<Parcel>>, AppError> {
    let user_id = point_user(employee, collaborator)?;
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
    /// The receiver's ID and signature (APP-03).
    receipt: Receipt,
}

#[derive(Serialize)]
struct HandedOver {
    id: i32,
    tracking_code: String,
    status: &'static str,
}

/// Hands a parcel over to its recipient, who shows a DNI or NIE and signs
/// (PO, December 21): the shipment moves to `delivered`, its `delivery` row
/// and signed delivery note are written, and the change goes to the status
/// history and the audit log under the caller.
async fn handover(
    State(state): State<AppState>,
    employee: Result<EmployeeAccess, AppError>,
    collaborator: Result<CollaboratorAccess, AppError>,
    body: Result<Json<Handover>, JsonRejection>,
) -> Result<Json<HandedOver>, AppError> {
    let user_id = point_user(employee, collaborator)?;
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid handover request".into()))?;
    let code = request.qr_code.trim();
    if code.is_empty() || code.chars().count() > 64 {
        return Err(AppError::InvalidRequest("Invalid QR code".into()));
    }
    let checked = request.receipt.check()?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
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
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let caller = current_user(&mut tx, user_id).await?;
    let delivered = ShipmentStatus::Delivered;
    // A retry after a lost answer stages no new events.
    let events = move_to(
        &mut tx,
        &state.events,
        &caller,
        id,
        &StatusUpdate::to(delivered),
    )
    .await?;
    let note = receipt::record(&mut tx, user_id, id, HandedBy::PickupPoint, checked).await?;
    receipt::store(&state, tx, note).await?;

    for event in events {
        state.events.dispatch(event);
    }
    Ok(Json(HandedOver {
        id,
        tracking_code,
        status: delivered.value(),
    }))
}
