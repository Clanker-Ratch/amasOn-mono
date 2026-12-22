//! Route proposal and confirmation (RUT-02). The system proposes one route per
//! vehicle with the parcels assigned to it, and the logistics manager confirms
//! or reorders it. Nothing goes out for delivery before that: the driver can
//! only start a `confirmed` route (see `shipments::driver_route`).
//!
//! A route mixes the deliveries of the parcels assigned to the vehicle with the
//! home collections shared out to it. Once every stop is closed the route is
//! closed too, and the vehicle can get another one the same day.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    routing::{get, patch, post},
};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain::{
    events::DomainEvent,
    geo::Point,
    routing::{Pace, Stop as RoutedStop, arrival_times, nearest_neighbour},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::MySqlConnection;

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    shipments::{collection::share_collections, wire_time},
    tables::sql,
};

/// The routes of the day are managed by logistics, like shipments. A separate
/// code for the manager needs a role of the database team first.
struct ManageRoutes;

impl RoutePermission for ManageRoutes {
    const CODE: &'static str = "shipments.manage";
}

/// The vehicles that work on a day, with their assignment.
const ASSIGNMENTS: &str = "SELECT a.id,a.vehicle_id FROM {prefix}vehicle_assignment a
    JOIN {prefix}vehicle v ON v.id=a.vehicle_id
    WHERE a.assignment_date=? AND a.status<>'cancelled' AND a.source<>'rescue' AND v.status='active'
    ORDER BY a.vehicle_id FOR UPDATE";

const PROPOSED: &str = "proposed";
const CONFIRMED: &str = "confirmed";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/routes", get(list))
        .route("/api/v1/routes/propose", post(propose))
        .route("/api/v1/routes/{id}", patch(edit))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DayQuery {
    /// `YYYY-MM-DD`; today (Europe/Madrid) when missing.
    date: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteEdit {
    code: Option<String>,
    /// Every stop of the route, in the new order.
    stops: Option<Vec<i32>>,
    /// The only value is `confirmed`.
    status: Option<String>,
}

#[derive(Serialize)]
struct RouteView {
    id: i32,
    code: Option<String>,
    status: String,
    date: String,
    vehicle: VehicleView,
    driver: DriverView,
    stops: Vec<StopView>,
}

#[derive(Serialize)]
struct VehicleView {
    id: i32,
    plate_number: String,
}

#[derive(Serialize)]
struct DriverView {
    id: i32,
    name: String,
    email: String,
}

#[derive(Serialize)]
struct StopView {
    id: i32,
    order: i16,
    #[serde(rename = "type")]
    kind: String,
    status: String,
    shipment_id: Option<i32>,
    tracking_code: Option<String>,
    name: Option<String>,
    address: Option<String>,
    city: Option<String>,
    /// When the vehicle is expected at the stop (RUT-03), with the Madrid offset.
    estimated_time: Option<String>,
}

type RouteRow = (
    i32,
    Option<String>,
    String,
    String,
    i32,
    String,
    i32,
    String,
    String,
);
type StopRow = (
    i32,
    i32,
    i16,
    String,
    String,
    Option<i32>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);
type ParcelRow = (i32, Option<i32>, Option<f64>, Option<f64>);

fn route_code_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|e| e.is_unique_violation() && e.message().contains("uq_route_code"))
    {
        return AppError::Conflict {
            code: "DUPLICATE_ROUTE_CODE",
            message: "A route with that code already exists",
        };
    }
    database_error(error)
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Route database operation failed".into())
}

/// The day of the query, today in Madrid when it is missing.
fn day(query: Result<Query<DayQuery>, QueryRejection>) -> Result<NaiveDate, AppError> {
    let Query(query) = query?;
    match query.date {
        None => Ok(domain::time::madrid_date(&Utc::now())),
        Some(text) => NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map_err(|_| AppError::InvalidRequest("The date must be YYYY-MM-DD".into())),
    }
}

async fn list(
    State(state): State<AppState>,
    _access: RequirePermission<ManageRoutes>,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AppError> {
    let date = day(query)?;
    let mut connection = state.database.acquire().await.map_err(database_error)?;
    load(&mut connection, date).await.map(Json)
}

/// Builds the proposed route of every vehicle that has an assignment and
/// parcels for the day. Asking again recalculates the proposed routes, which
/// picks up the parcels assigned since; confirmed routes are left as they are.
async fn propose(
    State(state): State<AppState>,
    access: RequirePermission<ManageRoutes>,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AppError> {
    let date = day(query)?;
    if date < domain::time::madrid_date(&Utc::now()) {
        return Err(AppError::InvalidRequest(
            "Routes cannot be proposed for a past day".into(),
        ));
    }
    let actor = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let depot = depot(&mut tx).await?;
    let plan = Plan::read(&mut tx).await?;

    let assignments: Vec<(i32, i32)> = sqlx::query_as(&sql(ASSIGNMENTS))
        .bind(date.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;

    // The stops of the old proposals are removed first, so that their
    // collections are shared out again among all the vehicles.
    let mut plannable = Vec::new();
    for (assignment_id, vehicle_id) in assignments.iter().copied() {
        let open: Option<(i32, String)> = sqlx::query_as(&sql(
            "SELECT id,CAST(status AS CHAR) FROM {prefix}route WHERE assignment_id=? AND status<>'closed' FOR UPDATE",
        ))
        .bind(assignment_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?;
        let open = match open {
            // A route the manager confirmed, or that is on the road, is not
            // recalculated. One whose remaining stops were cancelled is over.
            Some((id, status)) if status != PROPOSED => {
                if !close_if_nothing_left(&mut tx, actor, id, &status).await? {
                    continue;
                }
                None
            }
            open => open,
        };
        let route_id = open.map(|(id, _)| id);
        if let Some(id) = route_id {
            sqlx::query(&sql("DELETE FROM {prefix}route_stop WHERE route_id=?"))
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
        }

        plannable.push((assignment_id, vehicle_id, route_id));
    }

    let vehicle_ids: Vec<i32> = plannable.iter().map(|(_, vehicle, _)| *vehicle).collect();
    let mut collections = share_collections(&mut tx, date, &vehicle_ids).await?;
    // Sharing them out may have paired drivers who had no vehicle yet.
    if !collections.is_empty() {
        plannable.extend(
            sqlx::query_as::<_, (i32, i32)>(&sql(ASSIGNMENTS))
                .bind(date.to_string())
                .fetch_all(&mut *tx)
                .await
                .map_err(database_error)?
                .into_iter()
                .filter(|pair| !assignments.contains(pair))
                .map(|(assignment_id, vehicle_id)| (assignment_id, vehicle_id, None)),
        );
    }

    for (assignment_id, vehicle_id, route_id) in plannable {
        let parcels = parcels_of(&mut tx, vehicle_id).await?;
        let collected = collections.remove(&vehicle_id).unwrap_or_default();
        if parcels.is_empty() && collected.is_empty() {
            // Nothing left to do: an old proposal has no reason to stay.
            if let Some(id) = route_id {
                sqlx::query(&sql("DELETE FROM {prefix}route WHERE id=?"))
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
            }
            continue;
        }
        let route_id = match route_id {
            Some(id) => id,
            None => {
                let code = crate::master_data::generate_code("R");
                let id = sqlx::query(&sql(
                    "INSERT INTO {prefix}route (assignment_id,status,code) VALUES (?,'proposed',?)",
                ))
                .bind(assignment_id)
                .bind(&code)
                .execute(&mut *tx)
                .await
                .map_err(route_code_error)?
                .last_insert_id() as i32;
                audit::record(
                    &mut tx,
                    actor,
                    "create",
                    "route",
                    id,
                    None,
                    Some(json!({"status": PROPOSED, "stops": parcels.len() + collected.len(), "code": code})),
                )
                .await?;
                id
            }
        };

        let pickup_points: HashMap<i32, Option<i32>> = parcels
            .iter()
            .map(|(id, point, _, _)| (*id, *point))
            .collect();
        // A parcel to collect is `paid` and one to deliver `assigned`, so the
        // shipment id is enough to tell the stops apart.
        let located: Vec<RoutedStop> = parcels
            .iter()
            .map(|(id, _, lat, lon)| RoutedStop {
                id: *id,
                location: lat.zip(*lon).map(|(lat, lon)| Point { lat, lon }),
            })
            .chain(collected.iter().map(|collection| RoutedStop {
                id: collection.shipment_id,
                location: collection.location,
            }))
            .collect();
        for (index, shipment_id) in nearest_neighbour(depot, &located).into_iter().enumerate() {
            let pickup_point = pickup_points.get(&shipment_id).copied().flatten();
            let kind = if !pickup_points.contains_key(&shipment_id) {
                "pickup"
            } else if pickup_point.is_some() {
                "pickup_point"
            } else {
                "delivery"
            };
            sqlx::query(&sql(
                "INSERT INTO {prefix}route_stop (route_id,stop_order,type,shipment_id,pickup_point_id,status)
                 VALUES (?,?,?,?,?,'pending')",
            ))
            .bind(route_id)
            .bind(index as i16 + 1)
            .bind(kind)
            .bind(shipment_id)
            .bind(pickup_point)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        estimate(&mut tx, route_id, date, depot, &plan).await?;
    }
    let routes = load(&mut tx, date).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(routes))
}

/// Closes a confirmed or started route that has no stop left to visit, which
/// happens when its last parcels are cancelled. Returns whether it did.
async fn close_if_nothing_left(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    actor: i32,
    route_id: i32,
    status: &str,
) -> Result<bool, AppError> {
    let pending: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}route_stop t
         LEFT JOIN {prefix}v_shipment s ON s.id=t.shipment_id
         WHERE t.route_id=? AND t.status='pending' AND COALESCE(s.status,'registered')<>'cancelled')",
    ))
    .bind(route_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if pending {
        return Ok(false);
    }
    // A route that never started has no end time (route_chk3).
    sqlx::query(&sql(
        "UPDATE {prefix}route SET status='closed',
         finished_at=IF(started_at IS NULL,NULL,UTC_TIMESTAMP()) WHERE id=?",
    ))
    .bind(route_id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    audit::record(
        tx,
        actor,
        "update",
        "route",
        route_id,
        Some(json!({"status": status})),
        Some(json!({"status": "closed"})),
    )
    .await?;
    Ok(true)
}

/// Reorders the stops of a proposed route and/or confirms it.
async fn edit(
    State(state): State<AppState>,
    access: RequirePermission<ManageRoutes>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<RouteEdit>, JsonRejection>,
) -> Result<Json<RouteView>, AppError> {
    let Path(id) = path?;
    let Json(edit) = body.map_err(|_| AppError::InvalidRequest("Invalid route edit".into()))?;
    let confirm = match edit.status.as_deref() {
        None => false,
        Some(CONFIRMED) => true,
        Some(_) => {
            return Err(AppError::InvalidRequest(
                "The only status a route can be set to is confirmed".into(),
            ));
        }
    };
    let code = edit
        .code
        .as_deref()
        .map(crate::master_data::validate_code)
        .transpose()?;
    if edit.stops.is_none() && !confirm && code.is_none() {
        return Err(AppError::InvalidRequest(
            "Send the route code, new order of the stops or the status".into(),
        ));
    }

    let actor = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (status, previous_code): (String, Option<String>) = sqlx::query_as(&sql(
        "SELECT CAST(status AS CHAR),code FROM {prefix}route WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Route"))?;
    if status != PROPOSED {
        return Err(AppError::Conflict {
            code: "ROUTE_NOT_PROPOSED",
            message: "Only a proposed route can be changed",
        });
    }

    if let Some(code) = code
        && previous_code.as_deref() != Some(&code)
    {
        sqlx::query(&sql("UPDATE {prefix}route SET code=? WHERE id=?"))
            .bind(&code)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(route_code_error)?;
        audit::record(
            &mut tx,
            actor,
            "update",
            "route",
            id,
            Some(json!({"code": previous_code})),
            Some(json!({"code": code})),
        )
        .await?;
    }

    if let Some(order) = &edit.stops {
        reorder(&mut tx, id, order).await?;
        audit::record(
            &mut tx,
            actor,
            "update",
            "route_stops",
            id,
            None,
            Some(json!({"order": order})),
        )
        .await?;
    }
    let mut confirmed = None;
    if confirm {
        let stops: i64 = sqlx::query_scalar(&sql(
            "SELECT COUNT(*) FROM {prefix}route_stop WHERE route_id=? AND status='pending'",
        ))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        if stops == 0 {
            return Err(AppError::Conflict {
                code: "ROUTE_WITHOUT_STOPS",
                message: "A route without stops cannot be confirmed",
            });
        }
        sqlx::query(&sql(
            "UPDATE {prefix}route SET status='confirmed',confirmed_by=?,confirmed_at=UTC_TIMESTAMP() WHERE id=?",
        ))
        .bind(actor)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        audit::record(
            &mut tx,
            actor,
            "update",
            "route",
            id,
            Some(json!({"status": PROPOSED})),
            Some(json!({"status": CONFIRMED})),
        )
        .await?;
        confirmed = Some(who_drives(&mut tx, id).await?);
    }

    // The order or the moment changed, so the times do too.
    if edit.stops.is_some() || confirm {
        let date = route_date(&mut tx, id).await?;
        let depot = depot(&mut tx).await?;
        let plan = Plan::read(&mut tx).await?;
        estimate(&mut tx, id, date, depot, &plan).await?;
    }
    let view = load_one(&mut tx, id).await?;
    let actor_email: String =
        sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id=?"))
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
    let confirmed_event = if let Some((vehicle, driver)) = confirmed {
        Some(
            state
                .events
                .stage(
                    &mut *tx,
                    Some(&actor_email),
                    DomainEvent::RouteConfirmed {
                        route_id: id as u64,
                        vehicle,
                        driver,
                    },
                )
                .await?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(database_error)?;
    if let Some(event) = confirmed_event {
        state.events.dispatch(event);
    }
    Ok(Json(view))
}

/// Gives the stops the order the manager sent. It must name every stop of the
/// route once, so a screen that is out of date cannot silently drop a parcel.
async fn reorder(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    route_id: i32,
    order: &[i32],
) -> Result<(), AppError> {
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
        return Err(AppError::Conflict {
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
pub(crate) async fn depot(connection: &mut MySqlConnection) -> Result<Option<Point>, AppError> {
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
) -> Result<Vec<ParcelRow>, AppError> {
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

async fn who_drives(
    connection: &mut MySqlConnection,
    route_id: i32,
) -> Result<(String, String), AppError> {
    sqlx::query_as(&sql("SELECT v.plate_number,u.email FROM {prefix}route r
         JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id
         JOIN {prefix}vehicle v ON v.id=a.vehicle_id
         JOIN {prefix}driver d ON d.id=a.driver_id
         JOIN {prefix}app_user u ON u.id=d.user_id WHERE r.id=?"))
    .bind(route_id)
    .fetch_one(connection)
    .await
    .map_err(database_error)
}

const ROUTE_SELECT: &str =
    "SELECT r.id,r.code,CAST(r.status AS CHAR),CAST(a.assignment_date AS CHAR),
      v.id,v.plate_number,d.id,TRIM(CONCAT_WS(' ',u.name,u.last_name)),u.email
    FROM {prefix}route r
    JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id
    JOIN {prefix}vehicle v ON v.id=a.vehicle_id
    JOIN {prefix}driver d ON d.id=a.driver_id
    JOIN {prefix}app_user u ON u.id=d.user_id";

async fn load(
    connection: &mut MySqlConnection,
    date: NaiveDate,
) -> Result<Vec<RouteView>, AppError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!(
        "{ROUTE_SELECT} WHERE a.assignment_date=? AND r.status<>'closed' ORDER BY v.plate_number,r.id"
    )))
    .bind(date.to_string())
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    let ids: Vec<i32> = rows.iter().map(|row| row.0).collect();
    assemble(connection, rows, &ids).await
}

async fn load_one(connection: &mut MySqlConnection, id: i32) -> Result<RouteView, AppError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!("{ROUTE_SELECT} WHERE r.id=?")))
        .bind(id)
        .fetch_all(&mut *connection)
        .await
        .map_err(database_error)?;
    assemble(connection, rows, &[id])
        .await?
        .pop()
        .ok_or(AppError::NotFound("Route"))
}

async fn assemble(
    connection: &mut MySqlConnection,
    rows: Vec<RouteRow>,
    ids: &[i32],
) -> Result<Vec<RouteView>, AppError> {
    let mut stops: HashMap<i32, Vec<StopView>> = HashMap::new();
    if !ids.is_empty() {
        let marks = vec!["?"; ids.len()].join(",");
        let query = sql(&format!(
            "SELECT t.route_id,t.id,t.stop_order,CAST(t.type AS CHAR),CAST(t.status AS CHAR),t.shipment_id,
               s.tracking_code,
               CASE t.type WHEN 'pickup_point' THEN p.name WHEN 'pickup' THEN s.sender_name
                 ELSE s.recipient_name END,
               CASE t.type WHEN 'pickup_point' THEN p.address WHEN 'pickup' THEN s.sender_address
                 ELSE s.recipient_address END,
               CASE t.type WHEN 'pickup_point' THEN p.city WHEN 'pickup' THEN s.sender_city
                 ELSE s.recipient_city END,
               CAST(t.estimated_time AS CHAR)
             FROM {{prefix}}route_stop t
             LEFT JOIN {{prefix}}v_shipment s ON s.id=t.shipment_id
             LEFT JOIN {{prefix}}pickup_point p ON p.id=t.pickup_point_id
             WHERE t.route_id IN ({marks}) AND t.status NOT IN ('cancelled','reassigned')
               AND COALESCE(s.status,'registered')<>'cancelled'
             ORDER BY t.route_id,t.stop_order,t.id"
        ));
        let mut statement = sqlx::query_as::<_, StopRow>(&query);
        for id in ids {
            statement = statement.bind(id);
        }
        for (
            route_id,
            id,
            order,
            kind,
            status,
            shipment_id,
            tracking_code,
            name,
            address,
            city,
            time,
        ) in statement
            .fetch_all(&mut *connection)
            .await
            .map_err(database_error)?
        {
            stops.entry(route_id).or_default().push(StopView {
                id,
                order,
                kind,
                status,
                shipment_id,
                tracking_code,
                name,
                address,
                city,
                estimated_time: time.as_deref().map(wire_time).transpose()?,
            });
        }
    }
    Ok(rows
        .into_iter()
        .map(
            |(id, code, status, date, vehicle_id, plate_number, driver_id, name, email)| {
                RouteView {
                    id,
                    code,
                    status,
                    date,
                    vehicle: VehicleView {
                        id: vehicle_id,
                        plate_number,
                    },
                    driver: DriverView {
                        id: driver_id,
                        name,
                        email,
                    },
                    stops: stops.remove(&id).unwrap_or_default(),
                }
            },
        )
        .collect())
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
    async fn read(connection: &mut MySqlConnection) -> Result<Self, AppError> {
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
) -> Result<(), AppError> {
    let stops: Vec<(i32, Option<f64>, Option<f64>)> = sqlx::query_as(&sql(
        "SELECT t.id,
           CAST(IF(t.type='pickup',s.sender_latitude,COALESCE(p.latitude,s.destination_latitude)) AS DOUBLE),
           CAST(IF(t.type='pickup',s.sender_longitude,COALESCE(p.longitude,s.destination_longitude)) AS DOUBLE)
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
        .ok_or(AppError::Internal("Invalid route departure".into()))?;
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
) -> Result<NaiveDate, AppError> {
    let date: String = sqlx::query_scalar(&sql(
        "SELECT CAST(a.assignment_date AS CHAR) FROM {prefix}route r
         JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id WHERE r.id=?",
    ))
    .bind(route_id)
    .fetch_one(connection)
    .await
    .map_err(database_error)?;
    NaiveDate::parse_from_str(&date, "%Y-%m-%d")
        .map_err(|_| AppError::Internal("Invalid route date".into()))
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
