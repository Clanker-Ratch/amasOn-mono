//! Public shipment tracking and pickup points owned by the shipments service.

pub mod access;
mod create;
mod daily_assignment;
mod delivery;
mod detail;
pub mod deviation;
pub mod directory;
pub mod driver_alerts;
mod driver_route;
pub mod fulfilment;
pub mod label;
mod listing;
mod pickup_point;
mod public_pickup_points;
pub mod rates;
mod returns;
pub mod route_plan;
pub mod route_read;
mod route_write;
mod service_events;
mod status;
pub mod tracking;
pub mod warehouse;

use axum::{
    Json, Router,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;

use domain::{http::ApiErrorBody, shipment::ShipmentStatus, tables::sql, time::database_to_madrid};
use sqlx::MySqlPool;

#[derive(Debug)]
enum TrackingError {
    NotFound,
    Internal,
}

impl IntoResponse for TrackingError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND", "Shipment not found"),
            Self::Internal => {
                eprintln!("internal error: public shipment tracking failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "internal error",
                )
            }
        };
        (
            status,
            Json(ApiErrorBody {
                code,
                message: message.to_owned(),
            }),
        )
            .into_response()
    }
}

type TrackingRow = (i32, String, String, Option<String>, String, Option<String>);

#[derive(Serialize)]
struct Tracking {
    tracking_code: String,
    status: ShipmentStatus,
    estimated_delivery: Option<String>,
    approximate_location: Option<String>,
    history: Vec<PublicChange>,
}

#[derive(Serialize)]
struct PublicChange {
    status: ShipmentStatus,
    at: String,
    location: Option<String>,
}

pub fn public_tracking<S: Clone + Send + Sync + 'static>(database: MySqlPool) -> Router<S> {
    Router::new()
        .route("/api/v1/public/tracking/{code}", get(track))
        .with_state(database)
}

pub fn public_routes<S: Clone + Send + Sync + 'static>(database: MySqlPool) -> Router<S> {
    public_tracking(database.clone()).merge(public_pickup_points::routes(database))
}

async fn track(
    State(database): State<MySqlPool>,
    code: Result<Path<String>, PathRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Tracking>), TrackingError> {
    let Path(code) = code.map_err(|_| TrackingError::NotFound)?;
    let code = code.trim().to_ascii_uppercase();
    if code.len() > 20
        || code.is_empty()
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(TrackingError::NotFound);
    }

    let mut tx = database
        .begin()
        .await
        .map_err(|_| TrackingError::Internal)?;
    // Select only the public shipment fields and the locality names.
    let (id, tracking_code, status, estimated, destination, pickup): TrackingRow = sqlx::query_as(
        &sql("SELECT s.id,s.tracking_code,CAST(s.status AS CHAR),CAST(s.estimated_time AS CHAR),s.recipient_city,p.city
         FROM {prefix}v_shipment s LEFT JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id WHERE s.tracking_code=? AND s.status IS NOT NULL"),
    ).bind(code).fetch_optional(&mut *tx).await.map_err(|_| TrackingError::Internal)?.ok_or(TrackingError::NotFound)?;

    let changes = sqlx::query_as::<_, (String, String)>(&sql(
        "SELECT CAST(status AS CHAR),CAST(changed_at AS CHAR)
        FROM {prefix}shipment_status_history WHERE shipment_id=? ORDER BY sequence",
    ))
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| TrackingError::Internal)?;
    tx.commit().await.map_err(|_| TrackingError::Internal)?;

    let status = status
        .parse::<ShipmentStatus>()
        .map_err(|_| TrackingError::Internal)?;
    let location = |status| public_location(status, &destination, pickup.as_deref());
    let history = changes
        .into_iter()
        .map(|(status, at)| {
            let status = status
                .parse::<ShipmentStatus>()
                .map_err(|_| TrackingError::Internal)?;
            Ok(PublicChange {
                status,
                at: database_to_madrid(&at).map_err(|_| TrackingError::Internal)?,
                location: location(status),
            })
        })
        .collect::<Result<Vec<_>, TrackingError>>()?;
    let result = Tracking {
        tracking_code,
        status,
        estimated_delivery: estimated
            .as_deref()
            .map(database_to_madrid)
            .transpose()
            .map_err(|_| TrackingError::Internal)?,
        approximate_location: location(status),
        history,
    };
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(result)))
}

fn public_location(
    status: ShipmentStatus,
    destination: &str,
    pickup: Option<&str>,
) -> Option<String> {
    let city = match status {
        ShipmentStatus::OutForDelivery | ShipmentStatus::Delivered => Some(destination),
        ShipmentStatus::AtPickupPoint => pickup,
        _ => None,
    }?
    .trim();
    // A public location is a locality label, with no street number or coordinates.
    (!city.is_empty()
        && city
            .chars()
            .all(|ch| ch.is_alphabetic() || " -'’.".contains(ch)))
    .then(|| city.to_owned())
}
