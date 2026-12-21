//! Assignment in the warehouse (RUT-01): scanning a parcel's QR code proposes
//! the vehicle it goes in, and the operator accepts it or picks another one.
//! The rules live in `domain::assignment`; this module feeds them from the
//! service's tables and stores the operator's choice.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::HeaderMap,
};
use chrono::Utc;
use domain::{
    assignment::{Candidate, Parcel, rank},
    events::DomainEvent,
    geo::Point,
    shipment::ShipmentStatus,
    tables::sql,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::MySqlConnection;

use super::{
    access::{AccessError, AccessState},
    create::actor_email,
    daily_assignment::assign_free_drivers,
    service_events,
    status::{StatusUpdate, move_to},
};

const MANAGE: &str = "shipments.manage";

/// Length of the `shipment.qr_code` column.
const MAX_QR_LEN: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScanRequest {
    qr_code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AssignRequest {
    vehicle_id: i32,
}

#[derive(Serialize)]
pub(super) struct ScanResult {
    shipment: ScannedShipment,
    /// What the screen shows in large type. `None` when no vehicle can take the parcel.
    suggested_vehicle: Option<VehicleChoice>,
    /// The other vehicles that can take it, best first, for the operator to pick instead.
    alternatives: Vec<VehicleChoice>,
}

#[derive(Serialize)]
struct ScannedShipment {
    id: i32,
    tracking_code: String,
    status: ShipmentStatus,
    weight_grams: i32,
    recipient_city: String,
    /// The vehicle it was already assigned to, if any.
    assigned_vehicle_id: Option<i32>,
}

#[derive(Serialize, Clone)]
struct VehicleChoice {
    id: i32,
    plate_number: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Serialize)]
pub(super) struct Assignment {
    shipment_id: i32,
    status: ShipmentStatus,
    vehicle: VehicleChoice,
}

/// A shipment as the rules need it.
struct Scanned {
    shipment: ScannedShipment,
    parcel: Parcel,
}

/// A vehicle that is in service today with an available driver, with the
/// parcels it already carries.
struct Eligible {
    vehicle: VehicleChoice,
    candidate: Candidate,
}

type ShipmentRow = (
    i32,
    String,
    String,
    i32,
    String,
    Option<i32>,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    Option<f64>,
    Option<f64>,
);

type VehicleRow = (i32, String, String, f64, Option<f64>);

type LoadRow = (
    i32,
    i32,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    Option<f64>,
    Option<f64>,
);

const SHIPMENT_SELECT: &str =
    "SELECT s.id,s.tracking_code,CAST(s.status AS CHAR),s.weight_g,s.recipient_city,
    s.suggested_vehicle_id,s.length_cm,s.width_cm,s.height_cm,
    CAST(s.destination_latitude AS DOUBLE),CAST(s.destination_longitude AS DOUBLE)
    FROM {prefix}v_shipment s";

pub(super) async fn scan(
    State(state): State<AccessState>,
    headers: HeaderMap,
    body: Result<Json<ScanRequest>, JsonRejection>,
) -> Result<Json<ScanResult>, AccessError> {
    state.require_employee(&headers, MANAGE)?;
    let Json(request) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid warehouse scan request"))?;
    let code = request.qr_code.trim();
    if code.is_empty() || code.len() > MAX_QR_LEN || code.chars().any(char::is_control) {
        return Err(AccessError::InvalidRequest("Invalid QR code"));
    }

    let mut connection = state.database.acquire().await.map_err(database_error)?;
    let row: ShipmentRow = sqlx::query_as(&sql(&format!(
        "{SHIPMENT_SELECT} WHERE s.qr_code=? AND s.status IS NOT NULL"
    )))
    .bind(code)
    .fetch_optional(&mut *connection)
    .await
    .map_err(database_error)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let scanned = scanned(row)?;
    ensure_in_warehouse(scanned.shipment.status)?;

    let eligible = eligible_vehicles(&mut connection, scanned.shipment.id).await?;
    let candidates: Vec<Candidate> = eligible.iter().map(|e| e.candidate.clone()).collect();
    let mut ranked = rank(&scanned.parcel, &candidates)
        .into_iter()
        .filter_map(|id| eligible.iter().find(|e| e.candidate.vehicle_id == id))
        .map(|e| e.vehicle.clone());
    let suggested_vehicle = ranked.next();
    Ok(Json(ScanResult {
        shipment: scanned.shipment,
        suggested_vehicle,
        alternatives: ranked.collect(),
    }))
}

/// Stores the vehicle the operator chose and moves the shipment to `assigned`.
/// Any vehicle that can take the parcel is valid, not only the suggested one.
pub(super) async fn assign(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<AssignRequest>, JsonRejection>,
) -> Result<Json<Assignment>, AccessError> {
    let actor = state.require_employee(&headers, MANAGE)?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    let Json(request) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid assignment request"))?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let email = actor_email(&mut tx, actor).await?;
    // Locked first, so that two operators cannot fill the same last space.
    sqlx::query_scalar::<_, i32>(&sql(
        "SELECT id FROM {prefix}shipment WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let row: ShipmentRow = sqlx::query_as(&sql(&format!(
        "{SHIPMENT_SELECT} WHERE s.id=? AND s.status IS NOT NULL"
    )))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let scanned = scanned(row)?;
    ensure_in_warehouse(scanned.shipment.status)?;

    let eligible = eligible_vehicles(&mut tx, id).await?;
    let chosen = eligible
        .iter()
        .find(|e| e.vehicle.id == request.vehicle_id)
        .ok_or(AccessError::Conflict {
            code: "VEHICLE_NOT_AVAILABLE",
            message: "The vehicle is out of service or has no available driver today",
        })?;
    if chosen.candidate.check(&scanned.parcel).is_err() {
        return Err(AccessError::Conflict {
            code: "VEHICLE_OVERLOADED",
            message: "The parcel does not fit in the vehicle",
        });
    }

    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET suggested_vehicle_id=? WHERE id=?",
    ))
    .bind(chosen.vehicle.id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    move_to(
        &mut tx,
        actor,
        &email,
        id,
        &StatusUpdate::to(ShipmentStatus::Assigned),
    )
    .await?;
    service_events::stage(
        &mut tx,
        None,
        DomainEvent::UserAuditRecorded {
            user_id: actor,
            action: "update".into(),
            entity: "shipment_assignment".into(),
            entity_id: id,
            before: Some(json!({"vehicle_id": scanned.shipment.assigned_vehicle_id}).to_string()),
            after: Some(json!({"vehicle_id": chosen.vehicle.id}).to_string()),
        },
    )
    .await
    .map_err(|_| AccessError::Internal)?;
    let result = Assignment {
        shipment_id: id,
        status: ShipmentStatus::Assigned,
        vehicle: chosen.vehicle.clone(),
    };
    tx.commit().await.map_err(database_error)?;
    Ok(Json(result))
}

/// Only a parcel waiting in the warehouse can be assigned. An assigned one can
/// still change vehicle until its route goes out.
fn ensure_in_warehouse(status: ShipmentStatus) -> Result<(), AccessError> {
    if matches!(
        status,
        ShipmentStatus::InWarehouse | ShipmentStatus::Assigned
    ) {
        Ok(())
    } else {
        Err(AccessError::Conflict {
            code: "SHIPMENT_NOT_IN_WAREHOUSE",
            message: "The shipment is not waiting in the warehouse",
        })
    }
}

fn scanned(row: ShipmentRow) -> Result<Scanned, AccessError> {
    let (id, tracking_code, status, weight, city, vehicle, length, width, height, lat, lon) = row;
    Ok(Scanned {
        parcel: Parcel {
            weight_g: weight.max(0) as u64,
            volume_cm3: volume_cm3(length, width, height),
            destination: point(lat, lon),
        },
        shipment: ScannedShipment {
            id,
            tracking_code,
            status: status.parse().map_err(|_| AccessError::Internal)?,
            weight_grams: weight,
            recipient_city: city,
            assigned_vehicle_id: vehicle,
        },
    })
}

pub fn volume_cm3(length: Option<i16>, width: Option<i16>, height: Option<i16>) -> Option<u64> {
    let side = |value: i16| u64::try_from(value).ok();
    Some(side(length?)? * side(width?)? * side(height?)?)
}

pub fn point(lat: Option<f64>, lon: Option<f64>) -> Option<Point> {
    Some(Point {
        lat: lat?,
        lon: lon?,
    })
}

/// Rule 1: vehicles in service whose driver is available today, each with the
/// parcels already assigned to it. `except` is the shipment being assigned, so
/// a parcel that changes vehicle does not count twice.
async fn eligible_vehicles(
    connection: &mut MySqlConnection,
    except: i32,
) -> Result<Vec<Eligible>, AccessError> {
    let today = domain::time::madrid_date(&Utc::now());
    // Nobody sets who drives what by hand: the day's pairs are made here,
    // the first time they are needed (#526).
    assign_free_drivers(connection, today).await?;
    let vehicles: Vec<VehicleRow> = sqlx::query_as(&sql(
        "SELECT v.id,v.plate_number,CAST(v.type AS CHAR),CAST(v.max_load_kg AS DOUBLE),CAST(v.max_volume_m3 AS DOUBLE)
         FROM {prefix}vehicle v
         WHERE v.status='active' AND EXISTS (
           SELECT 1 FROM {prefix}vehicle_assignment a JOIN {prefix}driver d ON d.id=a.driver_id
           WHERE a.vehicle_id=v.id AND a.assignment_date=? AND a.status<>'cancelled' AND d.available=1)
         ORDER BY v.id",
    ))
    .bind(today.format("%Y-%m-%d").to_string())
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;

    let loads: Vec<LoadRow> = sqlx::query_as(&sql(
        "SELECT s.suggested_vehicle_id,s.weight_g,s.length_cm,s.width_cm,s.height_cm,
           CAST(s.destination_latitude AS DOUBLE),CAST(s.destination_longitude AS DOUBLE)
         FROM {prefix}v_shipment s
         WHERE s.status='assigned' AND s.suggested_vehicle_id IS NOT NULL AND s.id<>?",
    ))
    .bind(except)
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    let mut carried: HashMap<i32, Vec<LoadRow>> = HashMap::new();
    for load in loads {
        carried.entry(load.0).or_default().push(load);
    }

    Ok(vehicles
        .into_iter()
        .map(|(id, plate_number, kind, max_load_kg, max_volume_m3)| {
            let loads = carried.remove(&id).unwrap_or_default();
            Eligible {
                candidate: Candidate {
                    vehicle_id: id,
                    max_load_g: kg_to_g(max_load_kg),
                    max_volume_cm3: max_volume_m3.map(|m3| (m3 * 1_000_000.0).round() as u64),
                    loaded_g: loads.iter().map(|l| l.1.max(0) as u64).sum(),
                    loaded_volume_cm3: loads.iter().filter_map(|l| volume_cm3(l.2, l.3, l.4)).sum(),
                    stops: loads.iter().filter_map(|l| point(l.5, l.6)).collect(),
                },
                vehicle: VehicleChoice {
                    id,
                    plate_number,
                    kind,
                },
            }
        })
        .collect())
}

pub fn kg_to_g(kg: f64) -> u64 {
    (kg * 1000.0).round().max(0.0) as u64
}

fn database_error(_: sqlx::Error) -> AccessError {
    AccessError::Internal
}
