use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain::{
    geo::Point,
    routing::{Pace, Stop as RoutedStop, arrival_times, nearest_neighbour},
    tables::sql,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{MySql, MySqlConnection, Transaction};
use std::collections::HashMap;

const PROPOSED: &str = "proposed";
const CONFIRMED: &str = "confirmed";
type ParcelRow = (i32, Option<i32>, Option<f64>, Option<f64>);

pub enum WriteError {
    Database,
    InvalidRequest(String),
    Internal(String),
    NotFound(&'static str),
    Conflict {
        code: &'static str,
        message: &'static str,
    },
}
fn database_error(_: sqlx::Error) -> WriteError {
    WriteError::Database
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteEdit {
    stops: Option<Vec<i32>>,
    status: Option<String>,
}

pub struct RouteAudit {
    pub action: &'static str,
    pub entity: &'static str,
    pub id: i32,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

pub async fn propose(
    tx: &mut Transaction<'_, MySql>,
    date: NaiveDate,
) -> Result<Vec<RouteAudit>, WriteError> {
    if date < domain::time::madrid_date(&Utc::now()) {
        return Err(WriteError::InvalidRequest(
            "Routes cannot be proposed for a past day".into(),
        ));
    }
    let mut audit = Vec::new();
    let depot = depot(tx).await?;
    let plan = Plan::read(tx).await?;

    let assignments: Vec<(i32, i32)> = sqlx::query_as(&sql(
        "SELECT a.id,a.vehicle_id FROM {prefix}vehicle_assignment a
         JOIN {prefix}vehicle v ON v.id=a.vehicle_id
         WHERE a.assignment_date=? AND a.status<>'cancelled' AND a.source<>'rescue' AND v.status='active'
         ORDER BY a.vehicle_id FOR UPDATE",
    ))
    .bind(date.to_string())
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;

    for (assignment_id, vehicle_id) in assignments {
        let open: Option<(i32, String)> = sqlx::query_as(&sql(
            "SELECT id,CAST(status AS CHAR) FROM {prefix}route WHERE assignment_id=? AND status<>'closed' FOR UPDATE",
        ))
        .bind(assignment_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
        // A route the manager confirmed, or that is on the road, is not recalculated.
        if open.as_ref().is_some_and(|(_, status)| status != PROPOSED) {
            continue;
        }
        let route_id = open.map(|(id, _)| id);
        if let Some(id) = route_id {
            sqlx::query(&sql("DELETE FROM {prefix}route_stop WHERE route_id=?"))
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(database_error)?;
        }

        let parcels = parcels_of(tx, vehicle_id).await?;
        if parcels.is_empty() {
            // Nothing left to deliver: an old proposal has no reason to stay.
            if let Some(id) = route_id {
                sqlx::query(&sql("DELETE FROM {prefix}route WHERE id=?"))
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(database_error)?;
            }
            continue;
        }
        let route_id = match route_id {
            Some(id) => id,
            None => {
                let id = sqlx::query(&sql(
                    "INSERT INTO {prefix}route (assignment_id,status) VALUES (?,'proposed')",
                ))
                .bind(assignment_id)
                .execute(&mut **tx)
                .await
                .map_err(database_error)?
                .last_insert_id() as i32;
                audit.push(RouteAudit {
                    action: "create",
                    entity: "route",
                    id,
                    before: None,
                    after: Some(json!({"status": PROPOSED, "stops": parcels.len()})),
                });
                id
            }
        };

        let located: Vec<RoutedStop> = parcels
            .iter()
            .map(|(id, _, lat, lon)| RoutedStop {
                id: *id,
                location: lat.zip(*lon).map(|(lat, lon)| Point { lat, lon }),
            })
            .collect();
        let pickup_points: HashMap<i32, Option<i32>> = parcels
            .iter()
            .map(|(id, point, _, _)| (*id, *point))
            .collect();
        for (index, shipment_id) in nearest_neighbour(depot, &located).into_iter().enumerate() {
            let pickup_point = pickup_points.get(&shipment_id).copied().flatten();
            sqlx::query(&sql(
                "INSERT INTO {prefix}route_stop (route_id,stop_order,type,shipment_id,pickup_point_id,status)
                 VALUES (?,?,?,?,?,'pending')",
            ))
            .bind(route_id)
            .bind(index as i16 + 1)
            .bind(if pickup_point.is_some() { "pickup_point" } else { "delivery" })
            .bind(shipment_id)
            .bind(pickup_point)
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
        estimate(tx, route_id, date, depot, &plan).await?;
    }
    Ok(audit)
}

pub async fn edit(
    tx: &mut Transaction<'_, MySql>,
    actor: i32,
    id: i32,
    edit: RouteEdit,
) -> Result<(bool, Vec<RouteAudit>), WriteError> {
    let confirm = match edit.status.as_deref() {
        None => false,
        Some(CONFIRMED) => true,
        Some(_) => {
            return Err(WriteError::InvalidRequest(
                "The only status a route can be set to is confirmed".into(),
            ));
        }
    };
    if edit.stops.is_none() && !confirm {
        return Err(WriteError::InvalidRequest(
            "Send the new order of the stops or the status".into(),
        ));
    }

    let mut audit = Vec::new();
    let status: String = sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}route WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(WriteError::NotFound("Route"))?;
    if status != PROPOSED {
        return Err(WriteError::Conflict {
            code: "ROUTE_NOT_PROPOSED",
            message: "Only a proposed route can be changed",
        });
    }

    if let Some(order) = &edit.stops {
        reorder(tx, id, order).await?;
        audit.push(RouteAudit {
            action: "update",
            entity: "route_stops",
            id,
            before: None,
            after: Some(json!({"order":order})),
        });
    }

    if confirm {
        let stops: i64 = sqlx::query_scalar(&sql(
            "SELECT COUNT(*) FROM {prefix}route_stop WHERE route_id=? AND status='pending'",
        ))
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
        if stops == 0 {
            return Err(WriteError::Conflict {
                code: "ROUTE_WITHOUT_STOPS",
                message: "A route without stops cannot be confirmed",
            });
        }
        sqlx::query(&sql(
            "UPDATE {prefix}route SET status='confirmed',confirmed_by=?,confirmed_at=UTC_TIMESTAMP() WHERE id=?",
        ))
        .bind(actor)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
        audit.push(RouteAudit {
            action: "update",
            entity: "route",
            id,
            before: Some(json!({"status":PROPOSED})),
            after: Some(json!({"status":CONFIRMED})),
        });
    }

    // The order or the moment changed, so the times do too.
    let date = route_date(tx, id).await?;
    let depot = depot(tx).await?;
    let plan = Plan::read(tx).await?;
    estimate(tx, id, date, depot, &plan).await?;
    Ok((confirm, audit))
}
/// Gives the stops the order the manager sent. It must name every stop of the
/// route once, so a screen that is out of date cannot silently drop a parcel.
async fn reorder(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    route_id: i32,
    order: &[i32],
) -> Result<(), WriteError> {
    let current: Vec<(i32, String)> = sqlx::query_as(&sql(
        "SELECT id,CAST(status AS CHAR) FROM {prefix}route_stop WHERE route_id=? ORDER BY stop_order,id",
    ))
    .bind(route_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    // Stops that left the route (cancelled shipments) are not shown, so they are not sent.
    let shown: Vec<i32> = current
        .iter()
        .filter(|(_, status)| status == "pending")
        .map(|(id, _)| *id)
        .collect();
    let mut sent = order.to_vec();
    sent.sort_unstable();
    let mut expected = shown.clone();
    expected.sort_unstable();
    if sent != expected {
        return Err(WriteError::Conflict {
            code: "STOPS_CHANGED",
            message: "The stops sent are not the stops of the route",
        });
    }
    let hidden = current
        .iter()
        .filter(|(_, status)| status != "pending")
        .map(|(id, _)| *id);
    // Negative first: the (route, order) pair is unique, so two stops cannot swap in one step.
    sqlx::query(&sql(
        "UPDATE {prefix}route_stop SET stop_order=-stop_order WHERE route_id=?",
    ))
    .bind(route_id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    for (index, stop_id) in order.iter().copied().chain(hidden).enumerate() {
        sqlx::query(&sql(
            "UPDATE {prefix}route_stop SET stop_order=? WHERE id=? AND route_id=?",
        ))
        .bind(index as i16 + 1)
        .bind(stop_id)
        .bind(route_id)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

/// Where the routes start: the first active warehouse with coordinates.
pub async fn depot(connection: &mut MySqlConnection) -> Result<Option<Point>, WriteError> {
    let row: Option<(f64, f64)> = sqlx::query_as(&sql(
        "SELECT CAST(latitude AS DOUBLE),CAST(longitude AS DOUBLE) FROM {prefix}warehouse
         WHERE active=1 AND latitude IS NOT NULL AND longitude IS NOT NULL ORDER BY id LIMIT 1",
    ))
    .fetch_optional(connection)
    .await
    .map_err(database_error)?;
    Ok(row.map(|(lat, lon)| Point { lat, lon }))
}

/// The parcels assigned to a vehicle that are not on another route yet, with
/// the pickup point they go to and where they go.
async fn parcels_of(
    connection: &mut MySqlConnection,
    vehicle_id: i32,
) -> Result<Vec<ParcelRow>, WriteError> {
    sqlx::query_as(&sql(
        "SELECT s.id,s.pickup_point_id,
           CAST(COALESCE(p.latitude,s.destination_latitude) AS DOUBLE),
           CAST(COALESCE(p.longitude,s.destination_longitude) AS DOUBLE)
         FROM {prefix}v_shipment s LEFT JOIN {prefix}pickup_point p ON p.id=s.pickup_point_id
         WHERE s.status='assigned' AND s.suggested_vehicle_id=? AND NOT EXISTS (
           SELECT 1 FROM {prefix}route_stop t WHERE t.shipment_id=s.id AND t.status='pending' AND t.type<>'pickup')
         ORDER BY s.id",
    ))
    .bind(vehicle_id)
    .fetch_all(connection)
    .await
    .map_err(database_error)
}

/// Settings of the estimate, read from the `setting` table (RUT-03). A missing
/// or invalid value falls back to its default, so a typo cannot stop routes
/// from being proposed.
struct Plan {
    /// Wall-clock time in Madrid at which the vehicles leave the warehouse.
    departure: NaiveTime,
    pace: Pace,
}

const DEPARTURE_KEY: &str = "routes.departure_time";
const STOP_MINUTES_KEY: &str = "routes.delivery_minutes";
const SPEED_KEY: &str = "routes.average_speed_kmh";

impl Plan {
    async fn read(connection: &mut MySqlConnection) -> Result<Self, WriteError> {
        let rows: Vec<(String, String)> = sqlx::query_as(&sql(
            "SELECT setting_key,setting_value FROM {prefix}setting WHERE setting_key IN (?,?,?)",
        ))
        .bind(DEPARTURE_KEY)
        .bind(STOP_MINUTES_KEY)
        .bind(SPEED_KEY)
        .fetch_all(connection)
        .await
        .map_err(database_error)?;
        Ok(Self::from_settings(&rows))
    }

    fn from_settings(rows: &[(String, String)]) -> Self {
        let value = |key: &str| {
            rows.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.trim())
        };
        Self {
            departure: value(DEPARTURE_KEY)
                .and_then(|text| NaiveTime::parse_from_str(text, "%H:%M").ok())
                .unwrap_or(NaiveTime::from_hms_opt(9, 0, 0).expect("valid time")),
            pace: Pace {
                minutes_per_stop: value(STOP_MINUTES_KEY)
                    .and_then(|text| text.parse().ok())
                    .filter(|minutes| *minutes <= 120)
                    .unwrap_or(5),
                speed_kmh: value(SPEED_KEY)
                    .and_then(|text| text.parse().ok())
                    .filter(|speed| (5.0..=120.0).contains(speed))
                    .unwrap_or(30.0),
            },
        }
    }
}

/// Stores the expected arrival at every pending stop of the route, following
/// its current order. The vehicle cannot leave in the past, so on the day
/// itself the departure is never earlier than now.
async fn estimate(
    connection: &mut MySqlConnection,
    route_id: i32,
    date: NaiveDate,
    depot: Option<Point>,
    plan: &Plan,
) -> Result<(), WriteError> {
    let stops: Vec<(i32, Option<f64>, Option<f64>)> = sqlx::query_as(&sql(
        "SELECT t.id,CAST(COALESCE(p.latitude,s.destination_latitude) AS DOUBLE),
           CAST(COALESCE(p.longitude,s.destination_longitude) AS DOUBLE)
         FROM {prefix}route_stop t
         LEFT JOIN {prefix}v_shipment s ON s.id=t.shipment_id
         LEFT JOIN {prefix}pickup_point p ON p.id=t.pickup_point_id
         WHERE t.route_id=? AND t.status='pending' AND COALESCE(s.status,'registered')<>'cancelled'
         ORDER BY t.stop_order,t.id",
    ))
    .bind(route_id)
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    let scheduled = domain::time::madrid_to_utc(date, plan.departure)
        .ok_or(WriteError::Internal("Invalid route departure".into()))?;
    let departure = scheduled.max(Utc::now());
    let locations: Vec<Option<Point>> = stops
        .iter()
        .map(|(_, lat, lon)| lat.zip(*lon).map(|(lat, lon)| Point { lat, lon }))
        .collect();
    let arrivals: Vec<DateTime<Utc>> = arrival_times(departure, depot, &locations, plan.pace);
    for ((stop_id, _, _), arrival) in stops.iter().zip(arrivals) {
        sqlx::query(&sql(
            "UPDATE {prefix}route_stop SET estimated_time=? WHERE id=?",
        ))
        .bind(arrival.format("%Y-%m-%d %H:%M:%S").to_string())
        .bind(stop_id)
        .execute(&mut *connection)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

async fn route_date(
    connection: &mut MySqlConnection,
    route_id: i32,
) -> Result<NaiveDate, WriteError> {
    let date: String = sqlx::query_scalar(&sql(
        "SELECT CAST(a.assignment_date AS CHAR) FROM {prefix}route r
         JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id WHERE r.id=?",
    ))
    .bind(route_id)
    .fetch_one(connection)
    .await
    .map_err(database_error)?;
    NaiveDate::parse_from_str(&date, "%Y-%m-%d")
        .map_err(|_| WriteError::Internal("Invalid route date".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    #[test]
    fn uses_the_defaults_without_settings() {
        let plan = Plan::from_settings(&[]);
        assert_eq!(plan.departure, NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        assert_eq!(plan.pace.minutes_per_stop, 5);
        assert_eq!(plan.pace.speed_kmh, 30.0);
    }

    #[test]
    fn reads_the_configured_values() {
        let plan = Plan::from_settings(&[
            setting(DEPARTURE_KEY, " 07:30 "),
            setting(STOP_MINUTES_KEY, "8"),
            setting(SPEED_KEY, "42.5"),
        ]);
        assert_eq!(plan.departure, NaiveTime::from_hms_opt(7, 30, 0).unwrap());
        assert_eq!(plan.pace.minutes_per_stop, 8);
        assert_eq!(plan.pace.speed_kmh, 42.5);
    }

    #[test]
    fn invalid_values_fall_back_to_the_defaults() {
        let plan = Plan::from_settings(&[
            setting(DEPARTURE_KEY, "late"),
            setting(STOP_MINUTES_KEY, "-3"),
            setting(SPEED_KEY, "0"),
        ]);
        assert_eq!(plan.pace.minutes_per_stop, 5);
        assert_eq!(plan.pace.speed_kmh, 30.0);
        assert_eq!(plan.departure, NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    }
}
