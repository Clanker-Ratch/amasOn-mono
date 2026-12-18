//! Route deviation alarm (TRK-02): compares each position with the route the
//! vehicle is driving today and raises an alarm when it stays too far.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use domain::deviation::{
    DEFAULT_THRESHOLD_M, DeviationMonitor, clamp_threshold_m, distance_to_route_m,
};
use domain::events::DomainEvent;
use domain::geo::Point;
use domain::time::madrid_date;
use domain::tracking::{RouteDeviation, TrackingEvent, VehiclePosition};
use sqlx::MySqlPool;

use crate::{AppState, tables::sql};

/// How long the route of a vehicle is kept before it is read again. Routes
/// change a few times a day, and a position arrives every 5 seconds.
const ROUTE_CACHE: Duration = Duration::from_secs(60);

/// The route a vehicle is driving, as the alarm needs it.
#[derive(Debug, Clone)]
struct ActiveRoute {
    id: u64,
    path: Vec<Point>,
    threshold_m: u32,
}

struct Tracked {
    /// `None` when the vehicle has no confirmed route today: nothing to compare.
    route: Option<ActiveRoute>,
    loaded_at: Instant,
    monitor: DeviationMonitor,
}

/// Per-vehicle state of the alarm, shared by every positions socket.
#[derive(Clone, Default)]
pub struct DeviationWatch {
    vehicles: Arc<Mutex<HashMap<String, Tracked>>>,
}

impl DeviationWatch {
    /// Returns the alarm to raise for this position, if any.
    pub async fn check(
        &self,
        database: &MySqlPool,
        position: &VehiclePosition,
    ) -> Option<RouteDeviation> {
        let route = self.route_of(database, position).await?;
        let distance_m = distance_to_route_m(
            Point {
                lat: position.lat,
                lon: position.lon,
            },
            &route.path,
        )?;
        let raised = {
            let mut vehicles = self.vehicles.lock().expect("deviation state lock");
            let tracked = vehicles.get_mut(&position.vehicle)?;
            tracked
                .monitor
                .observe(distance_m, route.threshold_m, position.timestamp)
        };
        raised.then(|| RouteDeviation {
            vehicle: position.vehicle.clone(),
            route_id: route.id,
            // The distance is positive and below the Earth's diameter.
            distance_m: distance_m.round() as u32,
            threshold_m: route.threshold_m,
            timestamp: position.timestamp,
        })
    }

    /// The route of the vehicle, read again when the cached one is old.
    async fn route_of(
        &self,
        database: &MySqlPool,
        position: &VehiclePosition,
    ) -> Option<ActiveRoute> {
        {
            let vehicles = self.vehicles.lock().expect("deviation state lock");
            if let Some(tracked) = vehicles.get(&position.vehicle)
                && tracked.loaded_at.elapsed() < ROUTE_CACHE
            {
                return tracked.route.clone();
            }
        }
        // A database failure counts as "no route" for this minute: a missing
        // alarm is better than stopping the positions of the whole fleet.
        let route = match load_route(database, position).await {
            Ok(route) => route,
            Err(error) => {
                eprintln!(
                    "deviation: cannot read the route of {}: {error}",
                    position.vehicle
                );
                None
            }
        };
        let mut vehicles = self.vehicles.lock().expect("deviation state lock");
        let tracked = vehicles
            .entry(position.vehicle.clone())
            .or_insert_with(|| Tracked {
                route: None,
                loaded_at: Instant::now(),
                monitor: DeviationMonitor::default(),
            });
        // Another route (new day, new assignment) starts a clean deviation.
        if tracked.route.as_ref().map(|r| r.id) != route.as_ref().map(|r| r.id) {
            tracked.monitor = DeviationMonitor::default();
        }
        tracked.route = route.clone();
        tracked.loaded_at = Instant::now();
        route
    }
}

/// The route in progress or confirmed for the vehicle on the day of the
/// position. The vehicle of a position is identified by its plate.
async fn load_route(
    database: &MySqlPool,
    position: &VehiclePosition,
) -> Result<Option<ActiveRoute>, sqlx::Error> {
    let row = sqlx::query_as::<_, (i32, i32, Option<String>)>(&sql(
        "SELECT r.id, r.deviation_threshold_m, r.route_geometry
         FROM {prefix}v_route r
         JOIN {prefix}vehicle v ON v.id = r.vehicle_id
         WHERE v.plate_number = ? AND r.route_date = ?
           AND r.status IN ('confirmed', 'in_progress')
         ORDER BY r.id DESC
         LIMIT 1",
    ))
    .bind(position.vehicle.trim())
    .bind(madrid_date(&position.timestamp).to_string())
    .fetch_optional(database)
    .await?;
    Ok(row.and_then(|(id, threshold_m, geometry)| {
        let path = parse_geometry(&geometry?)?;
        Some(ActiveRoute {
            id: u64::try_from(id).ok()?,
            path,
            threshold_m: clamp_threshold_m(
                u32::try_from(threshold_m).unwrap_or(DEFAULT_THRESHOLD_M),
            ),
        })
    }))
}

/// Reads the stored geometry: the GeoJSON `LineString` of the road path
/// (`{"coordinates": [[lon, lat], ...]}`, as OSRM returns it) or just its
/// list of `[lon, lat]` pairs. Returns `None` for anything else, so a bad
/// geometry disables the alarm of that route instead of breaking the socket.
pub(crate) fn parse_geometry(text: &str) -> Option<Vec<Point>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let coordinates = match &value {
        serde_json::Value::Array(_) => &value,
        _ => value.get("coordinates")?,
    };
    let points: Option<Vec<Point>> = coordinates
        .as_array()?
        .iter()
        .map(|pair| {
            let (lon, lat) = (pair.get(0)?.as_f64()?, pair.get(1)?.as_f64()?);
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
                .then_some(Point { lat, lon })
        })
        .collect();
    points.filter(|points| !points.is_empty())
}

/// What the API does when the alarm is raised: tell the panel and publish
/// the domain event, so alerts and the audit log can follow it.
pub async fn announce(state: &AppState, deviation: RouteDeviation) {
    let event = state
        .events
        .stage(
            &state.database,
            None,
            DomainEvent::VehicleDeviated {
                vehicle: deviation.vehicle.clone(),
                route_id: deviation.route_id,
                distance_m: deviation.distance_m,
            },
        )
        .await;
    match event {
        Ok(event) => {
            state.events.dispatch(event);
        }
        Err(_) => eprintln!("Could not store a route deviation event"),
    }
    // Send only fails when no panel is connected, which is fine.
    drop(state.tracking.send(TrackingEvent::Deviation(deviation)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_geojson_line_string() {
        let path =
            parse_geometry(r#"{"type":"LineString","coordinates":[[-4.42,36.72],[-4.41,36.73]]}"#)
                .unwrap();
        assert_eq!(path.len(), 2);
        assert_eq!((path[0].lat, path[0].lon), (36.72, -4.42));
    }

    #[test]
    fn reads_a_plain_list_of_pairs() {
        assert_eq!(parse_geometry("[[-4.42,36.72]]").unwrap().len(), 1);
    }

    #[test]
    fn rejects_bad_geometry() {
        for text in [
            "",
            "null",
            "{}",
            "[]",
            "[[1]]",
            "[[-4.4,136.0]]",
            r#"{"coordinates":"x"}"#,
        ] {
            assert!(parse_geometry(text).is_none(), "{text}");
        }
    }
}
