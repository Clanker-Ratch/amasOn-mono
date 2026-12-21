//! Route and stop read models, assembled from the shipment service's tables.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::HeaderMap,
};
use chrono::{NaiveDate, Utc};
use domain::{
    tables::sql,
    time::{database_to_madrid, madrid_date},
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlConnection;

use super::access::{AccessError, AccessState};

#[derive(Serialize)]
pub struct RouteView {
    id: i32,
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
    estimated_time: Option<String>,
}

pub type RouteRow = (
    i32,
    String,
    String,
    i32,
    String,
    i32,
    Option<String>,
    Option<String>,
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

pub enum RouteReadError {
    Database,
    Timestamp,
    DirectoryUnavailable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DayQuery {
    date: Option<String>,
}

pub(super) fn day(
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<NaiveDate, AccessError> {
    let Query(query) = query.map_err(|_| AccessError::InvalidRequest("Invalid route query"))?;
    match query.date {
        None => Ok(madrid_date(&Utc::now())),
        Some(text) => NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map_err(|_| AccessError::InvalidRequest("The date must be YYYY-MM-DD")),
    }
}

pub(super) async fn list(
    State(state): State<AccessState>,
    headers: HeaderMap,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AccessError> {
    state.require_employee(&headers, "shipments.manage")?;
    let date = day(query)?;
    let mut connection = state
        .database
        .acquire()
        .await
        .map_err(|_| AccessError::Internal)?;
    read_day(&mut connection, date)
        .await
        .map(Json)
        .map_err(read_error)
}

const ROUTE_SELECT: &str = "SELECT r.id,CAST(r.status AS CHAR),CAST(a.assignment_date AS CHAR),
                v.id,v.plate_number,d.id,u.name,u.email
         FROM {prefix}route r
         JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id
         JOIN {prefix}vehicle v ON v.id=a.vehicle_id
         JOIN {prefix}driver d ON d.id=a.driver_id
         LEFT JOIN {prefix}shipment_user u ON u.user_id=d.user_id";

pub(super) async fn read_day(
    connection: &mut MySqlConnection,
    date: NaiveDate,
) -> Result<Vec<RouteView>, RouteReadError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!(
        "{ROUTE_SELECT} WHERE a.assignment_date=? AND r.status<>'closed' ORDER BY v.plate_number,r.id"
    )))
    .bind(date.to_string())
    .fetch_all(&mut *connection)
    .await
    .map_err(|_| RouteReadError::Database)?;
    let ids: Vec<i32> = rows.iter().map(|row| row.0).collect();
    assemble(connection, rows, &ids).await
}

pub(super) async fn read_one(
    connection: &mut MySqlConnection,
    id: i32,
) -> Result<Option<RouteView>, RouteReadError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!("{ROUTE_SELECT} WHERE r.id=?")))
        .bind(id)
        .fetch_all(&mut *connection)
        .await
        .map_err(|_| RouteReadError::Database)?;
    Ok(assemble(connection, rows, &[id]).await?.pop())
}

impl RouteView {
    pub(super) fn parties(&self) -> (String, String) {
        (self.vehicle.plate_number.clone(), self.driver.email.clone())
    }
}

pub(super) fn read_error(error: RouteReadError) -> AccessError {
    match error {
        RouteReadError::DirectoryUnavailable => AccessError::DirectoryUnavailable,
        _ => AccessError::Internal,
    }
}

/// Shared by the standalone route read and the legacy fallback.
pub async fn assemble(
    connection: &mut MySqlConnection,
    rows: Vec<RouteRow>,
    ids: &[i32],
) -> Result<Vec<RouteView>, RouteReadError> {
    let mut stops: HashMap<i32, Vec<StopView>> = HashMap::new();
    if !ids.is_empty() {
        let marks = vec!["?"; ids.len()].join(",");
        let query = sql(&format!(
            "SELECT t.route_id,t.id,t.stop_order,CAST(t.type AS CHAR),CAST(t.status AS CHAR),t.shipment_id,
               s.tracking_code,
               CASE t.type WHEN 'pickup_point' THEN p.name ELSE s.recipient_name END,
               CASE t.type WHEN 'pickup_point' THEN p.address ELSE s.recipient_address END,
               CASE t.type WHEN 'pickup_point' THEN p.city ELSE s.recipient_city END,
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
            .map_err(|_| RouteReadError::Database)?
        {
            let estimated_time = time
                .as_deref()
                .map(database_to_madrid)
                .transpose()
                .map_err(|_| RouteReadError::Timestamp)?;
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
                estimated_time,
            });
        }
    }
    rows.into_iter()
        .map(
            |(id, status, date, vehicle_id, plate_number, driver_id, name, email)| {
                Ok(RouteView {
                    id,
                    status,
                    date,
                    vehicle: VehicleView {
                        id: vehicle_id,
                        plate_number,
                    },
                    driver: DriverView {
                        id: driver_id,
                        name: name.ok_or(RouteReadError::DirectoryUnavailable)?,
                        email: email.ok_or(RouteReadError::DirectoryUnavailable)?,
                    },
                    stops: stops.remove(&id).unwrap_or_default(),
                })
            },
        )
        .collect()
}
