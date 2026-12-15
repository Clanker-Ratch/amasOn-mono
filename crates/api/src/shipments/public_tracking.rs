use axum::{
    Json, Router,
    extract::{Path, State, rejection::PathRejection},
    http::header,
    routing::get,
};
use serde::Serialize;

use super::{ShipmentStatus, database_error, wire_time};
use crate::{AppState, error::AppError, tables::sql};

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

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/public/tracking/{code}", get(track))
}

async fn track(
    State(state): State<AppState>,
    code: Result<Path<String>, PathRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Tracking>), AppError> {
    let Path(code) = code.map_err(|_| AppError::NotFound("Shipment"))?;
    let code = code.trim().to_ascii_uppercase();
    if code.len() > 20
        || code.is_empty()
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(AppError::NotFound("Shipment"));
    }

    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Select only the public shipment fields and the locality names.
    let (id, tracking_code, status, estimated, destination, pickup): TrackingRow = sqlx::query_as(
        &sql("SELECT s.id,s.tracking_code,CAST(s.status AS CHAR),CAST(s.estimated_time AS CHAR),s.recipient_city,p.city
         FROM {prefix}v_shipment s LEFT JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id WHERE s.tracking_code=? AND s.status IS NOT NULL"),
    ).bind(code).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(AppError::NotFound("Shipment"))?;

    let changes = sqlx::query_as::<_, (String, String)>(&sql(
        "SELECT CAST(status AS CHAR),CAST(changed_at AS CHAR)
        FROM {prefix}shipment_status_history WHERE shipment_id=? ORDER BY sequence",
    ))
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;

    let status = ShipmentStatus::from_database(status)?;
    let location = |status| public_location(status, &destination, pickup.as_deref());
    let history = changes
        .into_iter()
        .map(|(status, at)| {
            let status = ShipmentStatus::from_database(status)?;
            Ok(PublicChange {
                status,
                at: wire_time(&at)?,
                location: location(status),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let result = Tracking {
        tracking_code,
        status,
        estimated_delivery: estimated.as_deref().map(wire_time).transpose()?,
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
