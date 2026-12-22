use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, header},
    response::Html,
    routing::get,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use domain::events::{DomainEvent, EventEnvelope};
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySql, Transaction};
use uuid::Uuid;

use crate::{
    AppState, audit,
    auth::{CurrentUser, EmployeeAccess, RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

pub(crate) mod collection;
mod company;
mod customer_list;
mod daily_assignment;
mod driver_route;
mod pickup_point;
mod pickup_reception;
pub(crate) mod prepaid;
mod public_tracking;
mod receipt;
mod returns;
mod status;
pub(crate) mod store_order;
mod warehouse;

const MANAGE: &str = "shipments.manage";

struct ManageShipments;

impl RoutePermission for ManageShipments {
    const CODE: &'static str = MANAGE;
}
const RATE_COLUMNS: &str = "id, CAST(type AS CHAR), name, max_weight_g,
    COALESCE(max_length_cm,32767), COALESCE(max_width_cm,32767), COALESCE(max_height_cm,32767), price_cents";
const LABEL_COLUMNS: &str =
    "tracking_code,qr_code,recipient_name,recipient_address,recipient_postal_code,recipient_city";
const SUMMARY_FIELDS: &str = "'id',s.id,'tracking_code',s.tracking_code,
    'customer',JSON_OBJECT('id',c.id,'name',c.name),'recipient_name',s.recipient_name,
    'recipient_city',s.recipient_city,'status',s.status,'created_at',s.created_at";
const DETAIL_FIELDS: &str = "'qr_code',s.qr_code,'type',r.type,'amount_cents',s.amount_cents,
    'original_shipment_id',s.original_shipment_id,'order_id',s.order_id,
    'order_status',(SELECT o.status FROM {prefix}customer_order o WHERE o.id=s.order_id),
    'sender_name',s.sender_name,'sender_address',s.sender_address,'recipient_email',s.recipient_email,
    'recipient_phone',s.recipient_phone,'recipient_address',s.recipient_address,
    'recipient_postal_code',s.recipient_postal_code,'weight_grams',s.weight_g,'length_cm',s.length_cm,
    'width_cm',s.width_cm,'height_cm',s.height_cm,'rate',JSON_OBJECT('id',r.id,'type',r.type,'name',r.name,
    'max_weight_grams',r.max_weight_g,'max_length_cm',COALESCE(r.max_length_cm,32767),
    'max_width_cm',COALESCE(r.max_width_cm,32767),'max_height_cm',COALESCE(r.max_height_cm,32767),
    'price_cents',r.price_cents)";

type Tx<'a> = Transaction<'a, MySql>;
type RateRow = (i32, String, String, i32, i16, i16, i16, i32);
type HistoryRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<f64>,
);
type LabelRow = (String, String, String, String, String, String);
type LabelPage = ([(header::HeaderName, &'static str); 1], Html<String>);
type PickupPointRow = (i32, Option<String>, String, String, String, String);
/// `collect_at_sender`, sender postal code and city, drop-off point, delivery
/// point and number at the delivery point.
type CollectionRow = (
    bool,
    Option<String>,
    Option<String>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
);
type PaymentRow = (String, String, Option<String>);

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/rates", get(rates))
        .route("/api/v1/shipments", get(list).post(create))
        .route("/api/v1/shipments/{id}", get(get_one))
        .merge(status::routes())
        .merge(public_tracking::routes())
        .merge(returns::routes())
        .merge(prepaid::routes())
        .merge(customer_list::routes())
        .merge(company::routes())
        .merge(driver_route::routes())
        .merge(pickup_point::routes())
        .merge(pickup_reception::routes())
        .merge(warehouse::routes())
        .route("/api/v1/shipments/{id}/label", get(label))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ShipmentType {
    Letter,
    Parcel,
}

impl ShipmentType {
    fn value(self) -> &'static str {
        match self {
            Self::Letter => "letter",
            Self::Parcel => "parcel",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ShipmentStatus {
    Registered,
    Paid,
    InWarehouse,
    Assigned,
    OutForDelivery,
    Delivered,
    AtPickupPoint,
    Cancelled,
    Incident,
}

impl ShipmentStatus {
    fn from_database(status: String) -> Result<Self, AppError> {
        serde_json::from_value(Value::String(status))
            .map_err(|_| AppError::Internal("Invalid stored shipment status".into()))
    }

    fn from_query(status: &str) -> Result<Self, AppError> {
        serde_json::from_value(Value::String(status.to_owned()))
            .map_err(|_| AppError::InvalidRequest("Invalid shipment status".into()))
    }

    fn value(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Paid => "paid",
            Self::InWarehouse => "in_warehouse",
            Self::Assigned => "assigned",
            Self::OutForDelivery => "out_for_delivery",
            Self::Delivered => "delivered",
            Self::AtPickupPoint => "at_pickup_point",
            Self::Cancelled => "cancelled",
            Self::Incident => "incident",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewShipment {
    #[serde(rename = "type")]
    kind: ShipmentType,
    weight_grams: i32,
    length_cm: i16,
    width_cm: i16,
    height_cm: i16,
    customer_id: i32,
    sender_name: String,
    sender_address: String,
    recipient_name: String,
    recipient_phone: Option<String>,
    recipient_email: Option<String>,
    recipient_address: String,
    recipient_postal_code: String,
    recipient_city: String,
    /// The driver collects the parcel at the sender's address.
    #[serde(default)]
    collect_at_sender: bool,
    /// Pickup point where the sender leaves the parcel.
    #[serde(default)]
    drop_off_point_id: Option<i32>,
    /// Pickup point where the recipient collects it; without one it goes to
    /// the recipient's address.
    #[serde(default)]
    delivery_point_id: Option<i32>,
    #[serde(default)]
    sender_postal_code: Option<String>,
    #[serde(default)]
    sender_city: Option<String>,
}

fn valid_postal_code(value: &str) -> bool {
    value.len() == 5 && value.bytes().all(|byte| byte.is_ascii_digit())
}

impl NewShipment {
    /// Trims the recipient's email and phone, and drops the empty ones.
    fn trim_contacts(&mut self) {
        for contact in [&mut self.recipient_email, &mut self.recipient_phone] {
            *contact = contact
                .take()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
        }
    }

    fn validate(&self) -> Result<(), AppError> {
        if self.weight_grams <= 0
            || self.length_cm <= 0
            || self.width_cm <= 0
            || self.height_cm <= 0
        {
            return Err(AppError::InvalidRequest("Invalid shipment details".into()));
        }
        self.validate_addresses()
    }

    /// The customer, the sender and the recipient, without the parcel's
    /// size: a store order's shipment has no size (see `store_order`).
    fn validate_addresses(&self) -> Result<(), AppError> {
        let valid_text = |value: &str, max| {
            !value.trim().is_empty()
                && value.chars().count() <= max
                && !value.chars().any(char::is_control)
        };
        let email = |address: &str| {
            valid_text(address, 150)
                && !address.chars().any(char::is_whitespace)
                && address.split_once('@').is_some_and(|(local, host)| {
                    !local.is_empty() && !host.is_empty() && !host.contains('@')
                })
        };
        if self.customer_id <= 0
            || !valid_text(&self.sender_name, 150)
            || !valid_text(&self.sender_address, 200)
            || !valid_text(&self.recipient_name, 150)
            || !valid_text(&self.recipient_address, 200)
            || !valid_text(&self.recipient_city, 80)
            || !valid_postal_code(&self.recipient_postal_code)
            || self
                .sender_postal_code
                .as_deref()
                .is_some_and(|value| !valid_postal_code(value))
            || self
                .sender_city
                .as_deref()
                .is_some_and(|value| !valid_text(value, 80))
            // The driver needs to know where to go.
            || (self.collect_at_sender
                && (self.sender_postal_code.is_none() || self.sender_city.is_none()))
            || (self.collect_at_sender && self.drop_off_point_id.is_some())
            || self
                .recipient_email
                .as_deref()
                .is_some_and(|value| !email(value))
            || self
                .recipient_phone
                .as_deref()
                .is_some_and(|value| !valid_text(value, 20))
        {
            return Err(AppError::InvalidRequest("Invalid shipment details".into()));
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct Rate {
    id: i32,
    #[serde(rename = "type")]
    kind: String,
    name: String,
    max_weight_grams: i32,
    max_length_cm: i16,
    max_width_cm: i16,
    max_height_cm: i16,
    price_cents: i32,
}

impl From<RateRow> for Rate {
    fn from((id, kind, name, weight, length, width, height, price): RateRow) -> Self {
        Self {
            id,
            kind,
            name,
            max_weight_grams: weight,
            max_length_cm: length,
            max_width_cm: width,
            max_height_cm: height,
            price_cents: price,
        }
    }
}

impl Rate {
    fn accepts(&self, input: &NewShipment) -> bool {
        self.fits(
            input.weight_grams,
            [input.length_cm, input.width_cm, input.height_cm],
        )
    }

    /// The parcel fits when it weighs no more than the limit and each of its
    /// sorted sides fits the matching sorted limit, so it can be turned.
    fn fits(&self, weight_grams: i32, mut sides: [i16; 3]) -> bool {
        let mut limits = [self.max_length_cm, self.max_width_cm, self.max_height_cm];
        sides.sort_unstable();
        limits.sort_unstable();
        weight_grams <= self.max_weight_grams
            && sides
                .into_iter()
                .zip(limits)
                .all(|(side, limit)| side <= limit)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    /// A stored status, or `awaiting_drop_off` (see `list`).
    status: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

async fn rates(
    State(state): State<AppState>,
    _: RequirePermission<ManageShipments>,
) -> Result<Json<Vec<Rate>>, AppError> {
    let rows = sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 ORDER BY price_cents,id"
    )))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(Rate::from).collect()))
}

async fn list(
    State(state): State<AppState>,
    _: RequirePermission<ManageShipments>,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<Vec<Value>>, AppError> {
    let Query(query) = query?;
    let limit = query.limit.unwrap_or(50);
    if limit == 0 || limit > 100 {
        return Err(AppError::InvalidRequest("Invalid shipment limit".into()));
    }
    // Awaiting drop-off is not a stored status: a shipment that is `paid` and
    // has a drop-off point waits until that point receives it
    // (ENV-06), the same rule as the prepaid receipt.
    let (status, awaiting_drop_off) = match query.status.as_deref() {
        None => (None, false),
        Some(prepaid::AWAITING_DROP_OFF) => (Some(ShipmentStatus::Paid), true),
        Some(value) => (Some(ShipmentStatus::from_query(value)?), false),
    };
    let status = status.map(ShipmentStatus::value);
    let rows: Vec<String> = sqlx::query_scalar(&sql(&format!(
        "SELECT JSON_OBJECT({SUMMARY_FIELDS}) FROM {{prefix}}v_shipment s
        JOIN {{prefix}}customer c ON c.id=s.customer_id WHERE s.status IS NOT NULL AND (? IS NULL OR s.status=?)
        AND (?=0 OR s.drop_off_pickup_point_id IS NOT NULL)
        ORDER BY s.created_at DESC,s.id DESC LIMIT ? OFFSET ?"
    )))
    .bind(status)
    .bind(status)
    .bind(awaiting_drop_off)
    .bind(u32::from(limit))
    .bind(query.offset.unwrap_or_default())
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(|row| decode(&row))
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

async fn get_one(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Value>, AppError> {
    let Path(id) = path?;
    if !caller.allows(&state.database, MANAGE).await? {
        return status::accounting_summary(&state, &caller, id)
            .await
            .map(Json);
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let shipment = details(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(shipment))
}

async fn create(
    State(state): State<AppState>,
    access: RequirePermission<ManageShipments>,
    body: Result<Json<NewShipment>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let Json(mut input) =
        body.map_err(|_| AppError::InvalidRequest("Invalid shipment request".into()))?;
    input.trim_contacts();
    input.validate()?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let caller = current_user(&mut tx, access.employee.user_id).await?;
    let customer: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}customer WHERE id=? AND active=1 FOR UPDATE",
    ))
    .bind(input.customer_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if customer.is_none() {
        return Err(AppError::NotFound("Customer"));
    }
    register(&state, &caller, tx, &input, None).await
}

async fn register(
    state: &AppState,
    caller: &CurrentUser,
    mut tx: Tx<'_>,
    input: &NewShipment,
    original_id: Option<i32>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let registered = register_in(state, caller, &mut tx, input, original_id).await?;
    let shipment = details(&mut tx, registered.id).await?;
    tx.commit().await.map_err(database_error)?;
    state.events.dispatch(registered.event);
    Ok((StatusCode::CREATED, Json(shipment)))
}

struct Registered {
    id: i32,
    tracking_code: String,
    amount_cents: i32,
    event: EventEnvelope,
}

/// Registers a shipment inside the caller's transaction. The caller
/// dispatches the event after the commit.
async fn register_in(
    state: &AppState,
    caller: &CurrentUser,
    tx: &mut Tx<'_>,
    input: &NewShipment,
    original_id: Option<i32>,
) -> Result<Registered, AppError> {
    let rows = sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 AND type=? ORDER BY price_cents,id"
    )))
    .bind(input.kind.value())
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let rate = rows
        .into_iter()
        .map(Rate::from)
        .find(|rate| rate.accepts(input))
        .ok_or(AppError::Unprocessable {
            code: "NO_APPLICABLE_RATE",
            message: "No active rate fits this shipment".into(),
        })?;

    check_points(tx, input).await?;
    let (id, tracking_code) = insert(tx, caller.id, input, &rate, original_id).await?;
    if let Some(point_id) = input.delivery_point_id {
        assign_pickup_point(tx, id, point_id).await?;
    }
    sqlx::query(
        &sql("INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
                 VALUES (?,1,'registered',?,UTC_TIMESTAMP())"),
    )
    .bind(id)
    .bind(caller.id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    audit::record(tx, caller.id, "create", "shipment", id, None,
        Some(json!({"tracking_code":tracking_code,"customer_id":input.customer_id,"rate_id":rate.id,"status":"registered","amount_cents":rate.price_cents,"original_shipment_id":original_id}))).await?;
    let event = state
        .events
        .stage(
            &mut **tx,
            Some(&caller.email),
            DomainEvent::ShipmentRegistered {
                shipment_id: id as u64,
                tracking_code: tracking_code.clone(),
            },
        )
        .await?;
    Ok(Registered {
        id,
        tracking_code,
        amount_cents: rate.price_cents,
        event,
    })
}

/// Both pickup points a new shipment names must exist and be active.
async fn check_points(tx: &mut Tx<'_>, input: &NewShipment) -> Result<(), AppError> {
    for id in [input.drop_off_point_id, input.delivery_point_id]
        .into_iter()
        .flatten()
    {
        let point: Option<i32> = sqlx::query_scalar(&sql(
            "SELECT id FROM {prefix}pickup_point WHERE id=? AND active=1",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
        if point.is_none() {
            return Err(AppError::Unprocessable {
                code: "PICKUP_POINT_UNAVAILABLE",
                message: "The pickup point does not exist or is not active".into(),
            });
        }
    }
    Ok(())
}

async fn insert(
    tx: &mut Tx<'_>,
    actor: i32,
    input: &NewShipment,
    rate: &Rate,
    original_id: Option<i32>,
) -> Result<(i32, String), AppError> {
    for _ in 0..3 {
        let random = Uuid::new_v4().simple().to_string();
        let code = format!("AMS-{}", random[..16].to_ascii_uppercase());
        let result = sqlx::query(&sql("INSERT INTO {prefix}shipment
          (tracking_code,qr_code,customer_id,rate_id,sender_name,sender_address,recipient_name,recipient_phone,recipient_email,
           recipient_address,recipient_postal_code,recipient_city,weight_g,length_cm,width_cm,height_cm,amount_cents,
           original_shipment_id,created_by,collect_at_sender,drop_off_pickup_point_id,sender_postal_code,sender_city,
           created_at,updated_at)
           VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,UTC_TIMESTAMP(),UTC_TIMESTAMP())"))
            .bind(&code).bind(&code).bind(input.customer_id).bind(rate.id)
            .bind(input.sender_name.trim()).bind(input.sender_address.trim()).bind(input.recipient_name.trim())
            .bind(&input.recipient_phone).bind(&input.recipient_email).bind(input.recipient_address.trim())
            .bind(&input.recipient_postal_code).bind(input.recipient_city.trim()).bind(input.weight_grams)
            // A size of 0 is unknown, as in a store order: stored as NULL.
            .bind(known_size(input.length_cm)).bind(known_size(input.width_cm)).bind(known_size(input.height_cm))
            .bind(rate.price_cents)
            .bind(original_id).bind(actor)
            .bind(input.collect_at_sender).bind(input.drop_off_point_id)
            .bind(&input.sender_postal_code).bind(input.sender_city.as_deref().map(str::trim))
            .execute(&mut **tx).await;
        match result {
            Ok(result) => {
                let id = i32::try_from(result.last_insert_id())
                    .map_err(|_| AppError::Internal("Invalid shipment ID".into()))?;
                return Ok((id, code));
            }
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()) =>
            {
                continue;
            }
            Err(error) => return Err(database_error(error)),
        }
    }
    Err(AppError::Internal(
        "Could not assign a unique shipment code".into(),
    ))
}

fn known_size(side: i16) -> Option<i16> {
    (side > 0).then_some(side)
}

/// Audit entry of an action with no logged-in user, such as a payment
/// confirmed by the Redsys notification, so `user_id` stays empty.
async fn audit_system(
    tx: &mut sqlx::MySqlConnection,
    action: &str,
    id: i32,
    after: Value,
) -> Result<(), AppError> {
    sqlx::query(&sql("INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_before, data_after, occurred_at)
                 VALUES (NULL, ?, 'shipment', ?, NULL, ?, UTC_TIMESTAMP(3))"))
        .bind(action)
        .bind(i64::from(id))
        .bind(after.to_string())
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    Ok(())
}

/// Number a shipment within its point while holding the point row lock.
/// The transaction ties the number to the shipment; simultaneous orders or
/// prepaid shipments at the same point cannot receive the same number.
async fn assign_pickup_point(
    tx: &mut Tx<'_>,
    shipment_id: i32,
    point_id: i32,
) -> Result<i64, AppError> {
    let changed = sqlx::query(&sql(
        "UPDATE {prefix}pickup_point SET last_shipment_number=LAST_INSERT_ID(last_shipment_number+1) WHERE id=? AND active=1",
    )).bind(point_id).execute(&mut **tx).await.map_err(database_error)?;
    if changed.rows_affected() != 1 {
        return Err(AppError::Unprocessable {
            code: "PICKUP_POINT_UNAVAILABLE",
            message: "The pickup point does not exist or is not active".into(),
        });
    }
    let point_number: i64 = sqlx::query_scalar("SELECT CAST(LAST_INSERT_ID() AS SIGNED)")
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET pickup_point_id=?,point_number=? WHERE id=?",
    ))
    .bind(point_id)
    .bind(point_number)
    .bind(shipment_id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(point_number)
}

async fn details(tx: &mut Tx<'_>, id: i32) -> Result<Value, AppError> {
    let row: String = sqlx::query_scalar(&sql(&format!(
        "SELECT JSON_OBJECT({SUMMARY_FIELDS},{DETAIL_FIELDS}) FROM {{prefix}}v_shipment s
        JOIN {{prefix}}customer c ON c.id=s.customer_id JOIN {{prefix}}rate r ON r.id=s.rate_id WHERE s.id=? AND s.status IS NOT NULL"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let mut detail = decode(&row)?;
    let status = ShipmentStatus::from_query(detail["status"].as_str().unwrap_or_default())
        .map_err(|_| AppError::Internal("Invalid stored shipment status".into()))?;
    detail["next_statuses"] = json!(status.next());
    let rows = sqlx::query_as::<_, HistoryRow>(&sql("SELECT CAST(h.status AS CHAR), CAST(h.changed_at AS CHAR), u.email, h.comment,
        CAST(h.latitude AS DOUBLE), CAST(h.longitude AS DOUBLE)
        FROM {prefix}shipment_status_history h LEFT JOIN {prefix}app_user u ON u.id=h.user_id WHERE h.shipment_id=? ORDER BY h.sequence"))
        .bind(id).fetch_all(&mut **tx).await.map_err(database_error)?;
    detail["history"] = Value::Array(rows.into_iter().map(|(status, at, user, comment, lat, lon)| {
        let location = lat.zip(lon).map(|(latitude, longitude)| format!("{latitude:.6}, {longitude:.6}"));
        Ok(json!({"status":status,"changed_at":wire_time(&at)?,"changed_by":user,"comment":comment,"location":location}))
    }).collect::<Result<Vec<_>, AppError>>()?);
    let (collect, postal_code, city, drop_off, delivery, number): CollectionRow = sqlx::query_as(
        &sql("SELECT collect_at_sender,sender_postal_code,sender_city,
                    drop_off_pickup_point_id,pickup_point_id,point_number
             FROM {prefix}shipment WHERE id=?"),
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    detail["collect_at_sender"] = json!(collect);
    detail["sender_postal_code"] = json!(postal_code);
    detail["sender_city"] = json!(city);
    detail["point_number"] = json!(number);
    detail["drop_off_point"] = point(tx, drop_off).await?;
    detail["pickup_point"] = point(tx, delivery).await?;
    // The active payment (pending or collected) comes first; without one, the latest.
    let payment = sqlx::query_as::<_, PaymentRow>(&sql(
        "SELECT CAST(status AS CHAR),CAST(method AS CHAR),CAST(paid_at AS CHAR) FROM {prefix}payment
         WHERE shipment_id=? ORDER BY active_key IS NULL,id DESC LIMIT 1",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    detail["payment"] = match payment {
        Some((status, method, paid_at)) => {
            let paid_at = paid_at.as_deref().map(wire_time).transpose()?;
            json!({"status":status,"method":method,"paid_at":paid_at})
        }
        None => Value::Null,
    };
    Ok(detail)
}

/// A pickup point of a shipment as the API shows it, or null.
async fn point(tx: &mut Tx<'_>, id: Option<i32>) -> Result<Value, AppError> {
    let Some(id) = id else {
        return Ok(Value::Null);
    };
    let row = sqlx::query_as::<_, PickupPointRow>(&sql(
        "SELECT id,code,name,address,postal_code,city FROM {prefix}pickup_point WHERE id=?",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(row.map_or(Value::Null, |(id, code, name, address, postal_code, city)| {
        json!({"id":id,"code":code,"name":name,"address":address,"postal_code":postal_code,"city":city})
    }))
}

async fn label(
    State(state): State<AppState>,
    _: RequirePermission<ManageShipments>,
    path: Result<Path<i32>, PathRejection>,
) -> Result<LabelPage, AppError> {
    let Path(id) = path?;
    let row: LabelRow = sqlx::query_as(&sql(&format!(
        "SELECT {LABEL_COLUMNS} FROM {{prefix}}shipment WHERE id=?"
    )))
    .bind(id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    label_page(row)
}

/// The printable label with the QR code.
fn label_page(
    (code, payload, recipient, address, postal, city): LabelRow,
) -> Result<LabelPage, AppError> {
    let graphic = QrCode::new(payload.as_bytes())
        .map_err(|_| AppError::Internal("Shipment QR could not be generated".into()))?
        .render::<svg::Color>()
        .min_dimensions(180, 180)
        .build();
    // Drop the XML declaration before embedding the generated SVG in HTML.
    let svg = graphic
        .find("<svg")
        .map_or(graphic.as_str(), |index| &graphic[index..]);
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Html(format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Shipment label</title>\
        <main><h1>{}</h1>{svg}<p>{}<br>{}<br>{} {}</p></main></html>",
            escape(&code),
            escape(&recipient),
            escape(&address),
            escape(&postal),
            escape(&city)
        )),
    ))
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn decode(row: &str) -> Result<Value, AppError> {
    let mut value: Value = serde_json::from_str(row)
        .map_err(|_| AppError::Internal("Invalid shipment database row".into()))?;
    let time = value["created_at"]
        .as_str()
        .ok_or(AppError::Internal("Missing shipment timestamp".into()))?;
    value["created_at"] = json!(wire_time(time)?);
    Ok(value)
}

pub(crate) fn wire_time(value: &str) -> Result<String, AppError> {
    let instant: DateTime<Utc> = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
        .map_err(|_| AppError::Internal("Invalid shipment timestamp".into()))?
        .and_utc();
    Ok(domain::time::to_madrid_string(&instant))
}

pub(super) async fn current_user(tx: &mut Tx<'_>, id: i32) -> Result<CurrentUser, AppError> {
    let email = sqlx::query_scalar(&sql(
        "SELECT email FROM {prefix}app_user WHERE id=? AND active=1",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Unauthenticated)?;
    Ok(CurrentUser { id, email })
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Shipment database operation failed".into())
}
