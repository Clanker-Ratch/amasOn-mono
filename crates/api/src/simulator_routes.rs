//! The day's routes for the simulator (SIM-02). The simulator's service
//! account only holds `tracking.positions.send`, so it cannot use `/routes`,
//! which asks for `shipments.manage`: this read-only endpoint accepts its
//! token and nothing else.

use axum::{
    Json, Router,
    extract::{FromRequestParts, Query, State, rejection::QueryRejection},
    http::{header, request::Parts},
    routing::get,
};
use chrono::{NaiveDate, Utc};
use domain::geo::Point;
use serde::{Deserialize, Serialize};

use crate::{
    AppState, credentials::active_simulator, error::AppError, jwt::Purpose, routing::depot,
    tables::sql, tracking::parse_geometry,
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/simulator/routes", get(list))
}

/// A bearer token issued with `--issue-simulator-token` for an active
/// service account whose only permission is `tracking.positions.send`.
struct SimulatorAccess;

impl FromRequestParts<AppState> for SimulatorAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .and_then(|(_, token)| state.jwt.verify(token))
            .filter(|session| session.purpose == Purpose::Simulator)
            .ok_or(AppError::Unauthenticated)?;
        match active_simulator(&state.database, session.user_id).await {
            Ok(true) => Ok(Self),
            Ok(false) => Err(AppError::Unauthenticated),
            Err(_) => Err(AppError::Internal("Simulator lookup failed".into())),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DayQuery {
    /// `YYYY-MM-DD`; today (Europe/Madrid) when missing.
    date: Option<String>,
}

#[derive(Serialize)]
struct SimulatedRoute {
    route_id: i32,
    /// The plate of the vehicle, which is what a position names.
    vehicle: String,
    /// `road` when the route has a stored road geometry, `stops` when the
    /// path joins the warehouse and the stops with straight lines.
    path_kind: &'static str,
    /// `[lon, lat]` pairs, as GeoJSON.
    path: Vec<[f64; 2]>,
}

async fn list(
    State(state): State<AppState>,
    _access: SimulatorAccess,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<SimulatedRoute>>, AppError> {
    let Query(query) = query?;
    let date = match query.date {
        None => domain::time::madrid_date(&Utc::now()),
        Some(text) => NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map_err(|_| AppError::InvalidRequest("The date must be YYYY-MM-DD".into()))?,
    };
    let mut connection = state.database.acquire().await.map_err(failed)?;
    let routes: Vec<(i32, String, Option<String>)> =
        sqlx::query_as(&sql("SELECT r.id, v.plate_number, r.route_geometry
         FROM {prefix}v_route r JOIN {prefix}vehicle v ON v.id = r.vehicle_id
         WHERE r.route_date = ? AND r.status IN ('confirmed', 'in_progress')
         ORDER BY r.id"))
        .bind(date.to_string())
        .fetch_all(&mut *connection)
        .await
        .map_err(failed)?;
    let warehouse = depot(&mut connection).await?;

    let mut answer = Vec::with_capacity(routes.len());
    for (route_id, vehicle, geometry) in routes {
        let road = geometry
            .as_deref()
            .and_then(parse_geometry)
            .filter(|path| path.len() >= 2);
        let (path_kind, points) = match road {
            Some(path) => ("road", path),
            None => {
                let stops: Vec<(Option<f64>, Option<f64>)> =
                    sqlx::query_as(&sql("SELECT CAST(IF(t.type='pickup', s.sender_latitude,
                                COALESCE(p.latitude, s.destination_latitude)) AS DOUBLE),
                            CAST(IF(t.type='pickup', s.sender_longitude,
                                COALESCE(p.longitude, s.destination_longitude)) AS DOUBLE)
                     FROM {prefix}route_stop t
                     JOIN {prefix}v_shipment s ON s.id = t.shipment_id
                     LEFT JOIN {prefix}pickup_point p ON p.id = t.pickup_point_id
                     WHERE t.route_id = ? AND t.status IN ('pending', 'done')
                     ORDER BY t.stop_order"))
                    .bind(route_id)
                    .fetch_all(&mut *connection)
                    .await
                    .map_err(failed)?;
                let located = stops
                    .into_iter()
                    .filter_map(|(lat, lon)| lat.zip(lon).map(|(lat, lon)| Point { lat, lon }));
                ("stops", warehouse.into_iter().chain(located).collect())
            }
        };
        // A route that goes nowhere has nothing to simulate.
        if points.len() >= 2 {
            answer.push(SimulatedRoute {
                route_id,
                vehicle,
                path_kind,
                path: points.iter().map(|point| [point.lon, point.lat]).collect(),
            });
        }
    }
    Ok(Json(answer))
}

fn failed(_: sqlx::Error) -> AppError {
    AppError::Internal("Simulator routes database operation failed".into())
}
