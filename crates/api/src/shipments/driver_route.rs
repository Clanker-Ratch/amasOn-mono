//! The driver's route of today (APP-02): its stops in order, its start once
//! every parcel has been checked on board, and the closing of each stop.

use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Executor, MySql};

use super::{
    ShipmentStatus, Tx, current_user, database_error,
    receipt::{self, HandedBy, Receipt},
    status::{StatusUpdate, move_to},
    wire_time,
};
use crate::{AppState, audit, auth::DriverAccess, error::AppError, tables::sql};

const PENDING: &str = "pending";
/// A stop where the driver collects a parcel or a return at an address.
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

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/driver/todays-route", get(todays_route))
        .route("/api/v1/driver/todays-route/start", post(start))
        .route(
            "/api/v1/driver/todays-route/stops/{id}/close",
            post(close_stop),
        )
}

#[derive(Serialize)]
struct Route {
    id: i32,
    status: String,
    /// Plate number: the name `/ws/positions` gives to the vehicle.
    vehicle: String,
    stops: Vec<Stop>,
}

#[derive(Serialize)]
struct Stop {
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
async fn todays_route(
    State(state): State<AppState>,
    access: DriverAccess,
) -> Result<Json<Option<Route>>, AppError> {
    find(&state, access.user_id, None).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoadCheck {
    /// QR codes the driver scanned while loading the vehicle.
    scanned: Vec<String>,
}

/// Starts the route only if the scanned parcels are the ones assigned to it.
/// The app checks it too, but a rule is never enforced only in the client.
async fn start(
    State(state): State<AppState>,
    access: DriverAccess,
    body: Result<Json<LoadCheck>, JsonRejection>,
) -> Result<Json<Route>, AppError> {
    let Json(check) =
        body.map_err(|_| AppError::InvalidRequest("Invalid load check request".into()))?;
    let user_id = access.user_id;
    let route = find(&state, user_id, None)
        .await?
        .ok_or(AppError::NotFound("Route"))?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Locked first, so that two requests cannot start it at the same time.
    let status = lock_route(&mut tx, route.id).await?;
    if status == IN_PROGRESS {
        // A retry after a lost answer: the route is already on its way.
        tx.rollback().await.map_err(database_error)?;
        return reload(&state, user_id, None).await;
    }
    if status != "confirmed" {
        return Err(AppError::NotFound("Route"));
    }
    let caller = current_user(&mut tx, user_id).await?;
    let stops = stops(&mut *tx, route.id).await?;
    let mut load: Vec<(i32, &str)> = stops.iter().filter_map(Stop::load).collect();
    let expected: HashSet<&str> = load.iter().map(|(_, code)| *code).collect();
    let scanned: HashSet<&str> = check.scanned.iter().map(String::as_str).collect();
    if expected != scanned {
        return Err(AppError::Conflict {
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
    audit::record(
        &mut tx,
        user_id,
        "update",
        "route",
        route.id,
        Some(json!({"status":"confirmed"})),
        Some(json!({"status":"in_progress"})),
    )
    .await?;
    // Always in the same order, so that two transactions do not block each other.
    load.sort_unstable();
    let update = StatusUpdate::to(ShipmentStatus::OutForDelivery);
    let mut changed = Vec::new();
    for (shipment_id, _) in load {
        changed.extend(move_to(&mut tx, &state.events, &caller, shipment_id, &update).await?);
    }
    tx.commit().await.map_err(database_error)?;

    for event in changed {
        state.events.dispatch(event);
    }
    reload(&state, user_id, None).await
}

/// How a stop ends. A parcel handed to its customer also needs the
/// receiver's DNI or NIE and signature (APP-03), which become its `delivery`
/// row and a signed delivery note.
#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
enum StopClosing {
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
enum FailureReason {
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
async fn close_stop(
    State(state): State<AppState>,
    access: DriverAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<StopClosing>, JsonRejection>,
) -> Result<Json<Route>, AppError> {
    let Path(stop_id) = path?;
    let Json(closing) =
        body.map_err(|_| AppError::InvalidRequest("Invalid stop closing request".into()))?;
    let user_id = access.user_id;
    // Looked up by the stop: after the last one the route is already closed,
    // and both the answer and a retry still have to find it.
    let route = find(&state, user_id, Some(stop_id))
        .await?
        .ok_or(AppError::NotFound("Stop"))?;
    let (status, failure) = match &closing {
        StopClosing::Done { .. } => ("done", None),
        StopClosing::Failed { reason } => ("failed", Some(reason.text())),
    };

    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Locked first, so that two requests cannot close stops at the same time.
    let started = lock_route(&mut tx, route.id).await? == IN_PROGRESS;
    let caller = current_user(&mut tx, user_id).await?;
    let stops = stops(&mut *tx, route.id).await?;
    let stop = stops
        .iter()
        .find(|stop| stop.id == stop_id)
        .ok_or(AppError::NotFound("Stop"))?;
    if stop.status == status {
        // A retry after a lost answer: the stop is already closed like this.
        tx.rollback().await.map_err(database_error)?;
        return reload(&state, user_id, Some(stop_id)).await;
    }
    let current = stops.iter().find(|stop| stop.status == PENDING);
    if !started || current.is_none_or(|current| current.id != stop_id) {
        return Err(AppError::Conflict {
            code: "STOP_NOT_CURRENT",
            message: "This is not the current stop of a started route",
        });
    }
    if let StopClosing::Done { qr_code, .. } = &closing
        && *qr_code != stop.qr_code
    {
        return Err(AppError::Conflict {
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
            let receipt = receipt.as_ref().ok_or_else(|| {
                AppError::InvalidRequest("A delivery needs the receiver's ID and signature".into())
            })?;
            Some((shipment_id, receipt.check()?))
        }
        (
            StopClosing::Done {
                receipt: Some(_), ..
            },
            _,
            _,
        ) => {
            return Err(AppError::InvalidRequest(
                "Only a delivery to the customer is signed".into(),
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
    audit::record(
        &mut tx,
        user_id,
        "update",
        "route_stop",
        stop_id,
        Some(json!({"status":PENDING})),
        Some(json!({"status":status,"failure_reason":failure})),
    )
    .await?;
    // With nothing left to visit the route is over, and the vehicle can get
    // the next one of the day.
    let last = stops
        .iter()
        .all(|other| other.id == stop_id || other.status != PENDING);
    if last {
        sqlx::query(&sql(
            "UPDATE {prefix}route SET status='closed',finished_at=UTC_TIMESTAMP() WHERE id=?",
        ))
        .bind(route.id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        audit::record(
            &mut tx,
            user_id,
            "update",
            "route",
            route.id,
            Some(json!({"status":IN_PROGRESS})),
            Some(json!({"status":"closed"})),
        )
        .await?;
    }
    // What is collected keeps its status until the warehouse receives it.
    let delivered = match stop.kind.as_str() {
        _ if failure.is_some() => None,
        PICKUP => None,
        PICKUP_POINT => Some(ShipmentStatus::AtPickupPoint),
        _ => Some(ShipmentStatus::Delivered),
    };
    let mut change = Vec::new();
    if let Some((shipment_id, status)) = stop.shipment_id.zip(delivered) {
        change = move_to(
            &mut tx,
            &state.events,
            &caller,
            shipment_id,
            &StatusUpdate::to(status),
        )
        .await?;
    }
    let note = match signed {
        Some((shipment_id, checked)) => {
            let by = HandedBy::Driver { route_id: route.id };
            receipt::record(&mut tx, user_id, shipment_id, by, checked).await?
        }
        None => None,
    };
    receipt::store(&state, tx, note).await?;

    for event in change {
        state.events.dispatch(event);
    }
    reload(&state, user_id, Some(stop_id)).await
}

/// Locks the route until the transaction ends and returns its status.
async fn lock_route(tx: &mut Tx<'_>, route_id: i32) -> Result<String, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}route WHERE id=? FOR UPDATE",
    ))
    .bind(route_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)
}

async fn reload(
    state: &AppState,
    user_id: i32,
    stop_id: Option<i32>,
) -> Result<Json<Route>, AppError> {
    find(state, user_id, stop_id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound("Route"))
}

/// The open route of the driver for today. A started one goes first: a driver
/// can also have a rescue route waiting (FLT-04). With `stop_id` it is the
/// route of that stop, closed or not.
async fn find(
    state: &AppState,
    user_id: i32,
    stop_id: Option<i32>,
) -> Result<Option<Route>, AppError> {
    let today = domain::time::madrid_date(&Utc::now()).to_string();
    let route: Option<(i32, String, String)> = sqlx::query_as(&sql(
        "SELECT route.id,CAST(route.status AS CHAR),vehicle.plate_number
         FROM {prefix}route route
         JOIN {prefix}vehicle_assignment assignment ON assignment.id=route.assignment_id
         JOIN {prefix}driver driver ON driver.id=assignment.driver_id
         JOIN {prefix}vehicle vehicle ON vehicle.id=assignment.vehicle_id
         WHERE driver.user_id=? AND assignment.assignment_date=?
           AND assignment.status<>'cancelled' AND IF(? IS NULL,
             route.status IN ('confirmed','in_progress'),
             route.id=(SELECT route_id FROM {prefix}route_stop WHERE id=?))
         ORDER BY route.status='in_progress' DESC,route.id LIMIT 1",
    ))
    .bind(user_id)
    .bind(today)
    .bind(stop_id)
    .bind(stop_id)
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
) -> Result<Vec<Stop>, AppError> {
    let rows: Vec<StopRow> = sqlx::query_as(&sql(
        "SELECT stop.id,stop.stop_order,CAST(stop.type AS CHAR),CAST(stop.status AS CHAR),
           CASE stop.type WHEN 'pickup_point' THEN point.name WHEN 'pickup' THEN shipment.sender_name
             ELSE shipment.recipient_name END,
           CASE stop.type WHEN 'pickup_point' THEN point.address WHEN 'pickup' THEN COALESCE(original.recipient_address,shipment.sender_address)
             ELSE shipment.recipient_address END,
           CASE stop.type WHEN 'pickup_point' THEN point.postal_code WHEN 'pickup' THEN COALESCE(original.recipient_postal_code,shipment.sender_postal_code)
             ELSE shipment.recipient_postal_code END,
           CASE stop.type WHEN 'pickup_point' THEN point.city WHEN 'pickup' THEN COALESCE(original.recipient_city,shipment.sender_city)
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
                    estimated_time: estimated_time.as_deref().map(wire_time).transpose()?,
                })
            },
        )
        .collect()
}
