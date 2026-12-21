//! The driver's route of today (APP-02): its stops in order, its start once
//! every parcel has been checked on board, and the closing of each stop.
//! A signed delivery stages `delivery.signed` for management's delivery note.

use std::collections::HashSet;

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
    events::DomainEvent, receipt::Receipt, shipment::ShipmentStatus, tables::sql,
    time::database_to_madrid,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Executor, MySql, MySqlConnection};

use super::{
    access::{AccessError, AccessState},
    create::actor_email,
    delivery::{self, HandedBy, receipt_error},
    service_events,
    status::{StatusUpdate, move_to},
};

const PENDING: &str = "pending";
/// A stop where the driver collects a return: the customer still has it.
const PICKUP: &str = "pickup";
/// A stop where the driver leaves a parcel at a shop.
const PICKUP_POINT: &str = "pickup_point";
const IN_PROGRESS: &str = "in_progress";

type StopRow = (
    i32,
    i16,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i32>,
    Option<String>,
    Option<String>,
);

#[derive(Serialize)]
pub(super) struct Route {
    id: i32,
    status: String,
    /// Plate number: the name `/ws/positions` gives to the vehicle.
    vehicle: String,
    stops: Vec<Stop>,
}

#[derive(Serialize)]
pub(super) struct Stop {
    id: i32,
    order: i16,
    #[serde(rename = "type")]
    kind: String,
    status: String,
    name: Option<String>,
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
    phone: Option<String>,
    #[serde(skip)]
    shipment_id: Option<i32>,
    qr_code: Option<String>,
    estimated_time: Option<String>,
}

impl Stop {
    /// Parcels that leave the warehouse on board. A return is not one of them.
    fn load(&self) -> Option<(i32, &str)> {
        (self.status == PENDING && self.kind != PICKUP)
            .then(|| self.shipment_id.zip(self.qr_code.as_deref()))
            .flatten()
    }
}

/// Answers `null` when the driver has no route yet, which is not an error.
pub(super) async fn todays_route(
    State(state): State<AccessState>,
    headers: HeaderMap,
) -> Result<Json<Option<Route>>, AccessError> {
    let user_id = state.driver(&headers).await?;
    find(&state, user_id).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LoadCheck {
    /// QR codes the driver scanned while loading the vehicle.
    scanned: Vec<String>,
}

/// Starts the route only if the scanned parcels are the ones assigned to it.
/// The app checks it too, but a rule is never enforced only in the client.
pub(super) async fn start(
    State(state): State<AccessState>,
    headers: HeaderMap,
    body: Result<Json<LoadCheck>, JsonRejection>,
) -> Result<Json<Route>, AccessError> {
    let user_id = state.driver(&headers).await?;
    let Json(check) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid load check request"))?;
    let route = find(&state, user_id)
        .await?
        .ok_or(AccessError::NotFound("Route"))?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Locked first, so that two requests cannot start it at the same time.
    let status = lock_route(&mut tx, route.id).await?;
    if status == IN_PROGRESS {
        // A retry after a lost answer: the route is already on its way.
        tx.rollback().await.map_err(database_error)?;
        return reload(&state, user_id).await;
    }
    if status != "confirmed" {
        return Err(AccessError::NotFound("Route"));
    }
    let email = actor_email(&mut tx, user_id).await?;
    let stops = stops(&mut *tx, route.id).await?;
    let mut load: Vec<(i32, &str)> = stops.iter().filter_map(Stop::load).collect();
    let expected: HashSet<&str> = load.iter().map(|(_, code)| *code).collect();
    let scanned: HashSet<&str> = check.scanned.iter().map(String::as_str).collect();
    if expected != scanned {
        return Err(AccessError::Conflict {
            code: "LOAD_MISMATCH",
            message: "The scanned parcels are not the ones on this route",
        });
    }

    sqlx::query(&sql(
        "UPDATE {prefix}route SET status='in_progress',started_at=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(route.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit(
        &mut tx,
        user_id,
        "route",
        route.id,
        json!({"status":"confirmed"}),
        json!({"status":"in_progress"}),
    )
    .await?;
    // Always in the same order, so that two transactions do not block each other.
    load.sort_unstable();
    let update = StatusUpdate::to(ShipmentStatus::OutForDelivery);
    for (shipment_id, _) in load {
        move_to(&mut tx, user_id, &email, shipment_id, &update).await?;
    }
    tx.commit().await.map_err(database_error)?;
    reload(&state, user_id).await
}

/// How a stop ends. A parcel handed to its customer also needs the
/// receiver's DNI or NIE and signature (APP-03), which become its `delivery`
/// row and a signed delivery note.
#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum StopClosing {
    Done {
        /// Code the driver scanned at the stop; null if the stop has no parcel.
        qr_code: Option<String>,
        /// Delivery stops only: the receiver's ID and signature.
        receipt: Option<Receipt>,
    },
    Failed {
        reason: FailureReason,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FailureReason {
    Absent,
    WrongAddress,
    Refused,
}

impl FailureReason {
    /// Stored as text, which is what the manager reads.
    fn text(self) -> &'static str {
        match self {
            Self::Absent => "Nobody was there",
            Self::WrongAddress => "Wrong address",
            Self::Refused => "The customer refused",
        }
    }
}

/// Closes the current stop, done or not, so that the next one becomes current.
/// A parcel that could not be delivered stays out for delivery: it is still in
/// the vehicle, and what happens to it next is not decided here.
pub(super) async fn close_stop(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<StopClosing>, JsonRejection>,
) -> Result<Json<Route>, AccessError> {
    let user_id = state.driver(&headers).await?;
    let Path(stop_id) = path.map_err(|_| AccessError::InvalidRequest("Invalid stop ID"))?;
    let Json(closing) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid stop closing request"))?;
    let route = find(&state, user_id)
        .await?
        .ok_or(AccessError::NotFound("Route"))?;
    let (status, failure) = match &closing {
        StopClosing::Done { .. } => ("done", None),
        StopClosing::Failed { reason } => ("failed", Some(reason.text())),
    };

    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Locked first, so that two requests cannot close stops at the same time.
    let started = lock_route(&mut tx, route.id).await? == IN_PROGRESS;
    let email = actor_email(&mut tx, user_id).await?;
    let stops = stops(&mut *tx, route.id).await?;
    let stop = stops
        .iter()
        .find(|stop| stop.id == stop_id)
        .ok_or(AccessError::NotFound("Stop"))?;
    if stop.status == status {
        // A retry after a lost answer: the stop is already closed like this.
        tx.rollback().await.map_err(database_error)?;
        return reload(&state, user_id).await;
    }
    let current = stops.iter().find(|stop| stop.status == PENDING);
    if !started || current.is_none_or(|current| current.id != stop_id) {
        return Err(AccessError::Conflict {
            code: "STOP_NOT_CURRENT",
            message: "This is not the current stop of a started route",
        });
    }
    if let StopClosing::Done { qr_code, .. } = &closing
        && *qr_code != stop.qr_code
    {
        return Err(AccessError::Conflict {
            code: "PARCEL_MISMATCH",
            message: "The scanned parcel is not the one for this stop",
        });
    }
    // Only a parcel handed to its customer is signed for: a return is
    // collected and a pickup point receives the parcel for the customer.
    let signed = match (&closing, stop.kind.as_str(), stop.shipment_id) {
        (StopClosing::Done { receipt, .. }, kind, Some(shipment_id))
            if kind != PICKUP && kind != PICKUP_POINT =>
        {
            let receipt = receipt.as_ref().ok_or(AccessError::InvalidRequest(
                "A delivery needs the receiver's ID and signature",
            ))?;
            Some((shipment_id, receipt.check().map_err(receipt_error)?))
        }
        (
            StopClosing::Done {
                receipt: Some(_), ..
            },
            _,
            _,
        ) => {
            return Err(AccessError::InvalidRequest(
                "Only a delivery to the customer is signed",
            ));
        }
        _ => None,
    };

    sqlx::query(&sql(
        "UPDATE {prefix}route_stop SET status=?,failure_reason=?,actual_time=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(status)
    .bind(failure)
    .bind(stop_id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit(
        &mut tx,
        user_id,
        "route_stop",
        stop_id,
        json!({"status":PENDING}),
        json!({"status":status,"failure_reason":failure}),
    )
    .await?;
    // A collected return keeps its status until the warehouse receives it.
    let delivered = match stop.kind.as_str() {
        _ if failure.is_some() => None,
        PICKUP => None,
        PICKUP_POINT => Some(ShipmentStatus::AtPickupPoint),
        _ => Some(ShipmentStatus::Delivered),
    };
    if let Some((shipment_id, status)) = stop.shipment_id.zip(delivered) {
        move_to(
            &mut tx,
            user_id,
            &email,
            shipment_id,
            &StatusUpdate::to(status),
        )
        .await?;
    }
    if let Some((shipment_id, checked)) = signed {
        let by = HandedBy::Driver { route_id: route.id };
        delivery::record(&mut tx, user_id, &email, shipment_id, by, checked).await?;
    }
    tx.commit().await.map_err(database_error)?;
    reload(&state, user_id).await
}

/// Locks the route until the transaction ends and returns its status.
async fn lock_route(tx: &mut MySqlConnection, route_id: i32) -> Result<String, AccessError> {
    sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}route WHERE id=? FOR UPDATE",
    ))
    .bind(route_id)
    .fetch_one(tx)
    .await
    .map_err(database_error)
}

async fn reload(state: &AccessState, user_id: i32) -> Result<Json<Route>, AccessError> {
    find(state, user_id)
        .await?
        .map(Json)
        .ok_or(AccessError::NotFound("Route"))
}

/// The open route of the driver for today. A started one goes first: a driver
/// can also have a rescue route waiting (FLT-04).
async fn find(state: &AccessState, user_id: i32) -> Result<Option<Route>, AccessError> {
    let today = domain::time::madrid_date(&Utc::now()).to_string();
    let route: Option<(i32, String, String)> = sqlx::query_as(&sql(
        "SELECT route.id,CAST(route.status AS CHAR),vehicle.plate_number
         FROM {prefix}route route
         JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
         JOIN {prefix}driver driver ON driver.id=assignment.driver_id
         JOIN {prefix}vehicle vehicle ON vehicle.id=assignment.vehicle_id
         WHERE driver.user_id=? AND assignment.assignment_date=?
           AND assignment.status<>'cancelled' AND route.status IN ('confirmed','in_progress')
         ORDER BY route.status='in_progress' DESC,route.id LIMIT 1",
    ))
    .bind(user_id)
    .bind(today)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?;
    let Some((id, status, vehicle)) = route else {
        return Ok(None);
    };
    Ok(Some(Route {
        id,
        status,
        vehicle,
        stops: stops(&state.database, id).await?,
    }))
}

/// The stops in the order of the route. The ones that left it are not listed:
/// cancelled, moved to another route or with a cancelled shipment.
async fn stops(
    database: impl Executor<'_, Database = MySql>,
    route_id: i32,
) -> Result<Vec<Stop>, AccessError> {
    let rows: Vec<StopRow> = sqlx::query_as(&sql(
        "SELECT stop.id,stop.stop_order,CAST(stop.type AS CHAR),CAST(stop.status AS CHAR),
           CASE stop.type WHEN 'pickup_point' THEN point.name WHEN 'pickup' THEN shipment.sender_name
             ELSE shipment.recipient_name END,
           CASE stop.type WHEN 'pickup_point' THEN point.address WHEN 'pickup' THEN COALESCE(original.recipient_address,shipment.sender_address)
             ELSE shipment.recipient_address END,
           CASE stop.type WHEN 'pickup_point' THEN point.postal_code WHEN 'pickup' THEN original.recipient_postal_code
             ELSE shipment.recipient_postal_code END,
           CASE stop.type WHEN 'pickup_point' THEN point.city WHEN 'pickup' THEN original.recipient_city
             ELSE shipment.recipient_city END,
           CASE stop.type WHEN 'pickup_point' THEN point.phone WHEN 'pickup' THEN original.recipient_phone
             ELSE shipment.recipient_phone END,
           shipment.id,shipment.qr_code,CAST(stop.estimated_time AS CHAR)
         FROM {prefix}route_stop stop
         LEFT JOIN {prefix}v_shipment shipment ON shipment.id=stop.shipment_id
         LEFT JOIN {prefix}shipment original ON original.id=shipment.original_shipment_id
         LEFT JOIN {prefix}pickup_point point ON point.id=stop.pickup_point_id
         WHERE stop.route_id=? AND stop.status NOT IN ('cancelled','reassigned')
           AND COALESCE(shipment.status,'registered')<>'cancelled'
         ORDER BY stop.stop_order,stop.id",
    ))
    .bind(route_id)
    .fetch_all(database)
    .await
    .map_err(database_error)?;
    rows.into_iter()
        .map(
            |(
                id,
                order,
                kind,
                status,
                name,
                address,
                postal_code,
                city,
                phone,
                shipment_id,
                qr_code,
                estimated_time,
            )| {
                Ok(Stop {
                    id,
                    order,
                    kind,
                    status,
                    name,
                    address,
                    postal_code,
                    city,
                    phone,
                    shipment_id,
                    qr_code,
                    estimated_time: estimated_time
                        .as_deref()
                        .map(database_to_madrid)
                        .transpose()
                        .map_err(|_| AccessError::Internal)?,
                })
            },
        )
        .collect()
}

/// Management writes the audit entry of a driver's change.
async fn audit(
    connection: &mut MySqlConnection,
    user_id: i32,
    entity: &str,
    entity_id: i32,
    before: Value,
    after: Value,
) -> Result<(), AccessError> {
    service_events::stage(
        connection,
        None,
        DomainEvent::UserAuditRecorded {
            user_id,
            action: "update".into(),
            entity: entity.into(),
            entity_id,
            before: Some(before.to_string()),
            after: Some(after.to_string()),
        },
    )
    .await
    .map_err(|_| AccessError::Internal)
}

fn database_error(_: sqlx::Error) -> AccessError {
    AccessError::Internal
}
