use axum::{Json, Router, extract::State, routing::get};
use domain::{opening_hours, tables::sql};
use serde::Serialize;
use sqlx::MySqlPool;

use super::TrackingError;

const OPENING_HOURS: &str = "SELECT GROUP_CONCAT(CONCAT_WS(' ',weekday,
    TIME_TO_SEC(opens_at) DIV 60,TIME_TO_SEC(closes_at) DIV 60) ORDER BY weekday,opens_at)
    FROM {prefix}pickup_point_hours WHERE pickup_point_id=id";

pub fn routes<S: Clone + Send + Sync + 'static>(database: MySqlPool) -> Router<S> {
    Router::new()
        .route("/api/v1/public/pickup-points", get(public_pickup_points))
        .with_state(database)
}

fn format_hours(rows: &str) -> Result<String, TrackingError> {
    opening_hours::from_rows(rows)
        .map(|slots| opening_hours::display(&slots))
        .ok_or(TrackingError::Internal)
}

#[derive(Serialize)]
struct PublicPickupPoint {
    id: i32,
    name: String,
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
    opening_hours: Option<String>,
}

async fn public_pickup_points(
    State(database): State<MySqlPool>,
) -> Result<Json<Vec<PublicPickupPoint>>, TrackingError> {
    let rows = sqlx::query_as::<
        _,
        (
            i32,
            String,
            String,
            String,
            String,
            f64,
            f64,
            Option<String>,
        ),
    >(&sql(&format!(
        "SELECT id, name, address, postal_code, city, CAST(latitude AS DOUBLE),
                CAST(longitude AS DOUBLE), ({OPENING_HOURS})
         FROM {{prefix}}pickup_point WHERE active = 1 ORDER BY name, id"
    )))
    .fetch_all(&database)
    .await
    .map_err(|_| TrackingError::Internal)?;
    let points = rows
        .into_iter()
        .map(
            |(id, name, address, postal_code, city, latitude, longitude, hours)| {
                Ok(PublicPickupPoint {
                    id,
                    name,
                    address,
                    postal_code,
                    city,
                    latitude,
                    longitude,
                    opening_hours: hours.as_deref().map(format_hours).transpose()?,
                })
            },
        )
        .collect::<Result<Vec<_>, TrackingError>>()?;
    Ok(Json(points))
}
