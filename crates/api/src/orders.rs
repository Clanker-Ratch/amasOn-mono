//! Orders received by phone, email or the web (PED-01). Sales and
//! administration register them with `orders.manage`. The amounts are never
//! stored: `v_customer_order` adds up the lines. The delivery note and the
//! invoice are separate documents issued by hand from `documents::billing`.

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, post},
};
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use sqlx::{MySql, QueryBuilder, Transaction};
use uuid::Uuid;

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

mod manual;

type Tx<'a> = Transaction<'a, MySql>;

const ENTITY: &str = "customer_order";
const MAX_LINES: usize = 100;
const MAX_QUANTITY: i32 = 1_000_000;

pub(crate) struct ManageOrders;

impl RoutePermission for ManageOrders {
    const CODE: &'static str = "orders.manage";
}

type Access = RequirePermission<ManageOrders>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/orders", get(list).post(create))
        .route("/api/v1/orders/manual", post(manual::place))
        .route("/api/v1/orders/customers", get(manual::customers))
        .route(
            "/api/v1/orders/{id}",
            get(get_one).patch(edit).delete(cancel),
        )
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Phone,
    Email,
    Web,
}

impl Channel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Email => "email",
            Self::Web => "web",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewLine {
    pub product_id: i32,
    pub quantity: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewOrder {
    number: String,
    customer_id: i32,
    /// `YYYY-MM-DD`.
    order_date: String,
    channel: Channel,
    notes: Option<String>,
    origin_pickup_point_id: Option<i32>,
    destination_pickup_point_id: Option<i32>,
    lines: Vec<NewLine>,
}

/// Every field is optional; an empty `notes` clears them. The customer
/// cannot change: register a new order instead.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    order_date: Option<String>,
    channel: Option<Channel>,
    notes: Option<String>,
    #[serde(default, deserialize_with = "explicit_null")]
    origin_pickup_point_id: Option<Option<i32>>,
    #[serde(default, deserialize_with = "explicit_null")]
    destination_pickup_point_id: Option<Option<i32>>,
    lines: Option<Vec<NewLine>>,
}

fn explicit_null<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<i32>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    customer_id: Option<i32>,
    status: Option<String>,
    /// First order date included, `YYYY-MM-DD`.
    from: Option<String>,
    /// Order date it stops at, not included, `YYYY-MM-DD`.
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
struct Summary {
    id: i32,
    number: String,
    customer: CustomerRef,
    order_date: String,
    channel: String,
    status: String,
    handled_by: Option<i32>,
    notes: Option<String>,
    base_cents: i64,
    tax_cents: i64,
    total_cents: i64,
    /// The delivery note issued for this order, if any (one at most).
    delivery_note_id: Option<i32>,
    origin_pickup_point_id: Option<i32>,
    destination_pickup_point_id: Option<i32>,
    shipments: Vec<ShipmentRef>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct ShipmentRef {
    tracking_code: String,
    point_number: Option<i32>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
struct CustomerRef {
    id: i32,
    name: String,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
struct Line {
    id: i32,
    product_id: i32,
    product_name: String,
    quantity: i32,
    unit_price_cents: i32,
    vat_rate: f64,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub(crate) struct Order {
    #[serde(flatten)]
    summary: Summary,
    lines: Vec<Line>,
}

impl Order {
    pub(crate) fn total_cents(&self) -> i64 {
        self.summary.total_cents
    }
}

const STATUSES: [&str; 11] = [
    "registered",
    "in_logistics",
    "delivered",
    "cancelled",
    "returned",
    "in_preparation",
    "prepared",
    "shipped",
    "out_for_delivery",
    "received",
    "problem",
];

const SUMMARY: &str = "SELECT o.id, o.number, c.id, c.name, DATE_FORMAT(o.order_date,'%Y-%m-%d'),
    CAST(o.channel AS CHAR), CAST(o.status AS CHAR), o.handled_by, o.notes,
    o.base_cents, o.tax_cents, o.total_cents, d.id,
    o.origin_pickup_point_id,o.destination_pickup_point_id,
    CAST(COALESCE((SELECT JSON_ARRAYAGG(JSON_OBJECT('tracking_code',s.tracking_code,'point_number',s.point_number) ORDER BY s.id)
      FROM {prefix}shipment s WHERE s.order_id=o.id AND s.original_shipment_id IS NULL), JSON_ARRAY()) AS CHAR)
    FROM {prefix}v_customer_order o
    JOIN {prefix}customer c ON c.id = o.customer_id
    LEFT JOIN {prefix}delivery_note d ON d.order_id = o.id";

type SummaryRow = (
    i32,
    String,
    i32,
    String,
    String,
    String,
    String,
    Option<i32>,
    Option<String>,
    i64,
    i64,
    i64,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    String,
);

fn summary(row: SummaryRow) -> Result<Summary, AppError> {
    let (
        id,
        number,
        customer_id,
        customer_name,
        order_date,
        channel,
        status,
        handled_by,
        notes,
        base_cents,
        tax_cents,
        total_cents,
        delivery_note_id,
        origin_pickup_point_id,
        destination_pickup_point_id,
        shipments,
    ) = row;
    Ok(Summary {
        id,
        number,
        customer: CustomerRef {
            id: customer_id,
            name: customer_name,
        },
        order_date,
        channel,
        status,
        handled_by,
        notes,
        base_cents,
        tax_cents,
        total_cents,
        delivery_note_id,
        origin_pickup_point_id,
        destination_pickup_point_id,
        shipments: serde_json::from_str(&shipments)
            .map_err(|_| AppError::Internal("Invalid order shipment references".into()))?,
    })
}

async fn list(
    State(state): State<AppState>,
    _access: Access,
    filters: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<Summary>>, AppError> {
    let Query(filters) = filters?;
    let limit = filters.limit.unwrap_or(50);
    if limit == 0 || limit > 100 {
        return Err(invalid("The limit goes from 1 to 100"));
    }
    if let Some(status) = filters.status.as_deref()
        && !STATUSES.contains(&status)
    {
        return Err(invalid("Unknown order status"));
    }
    let from = filters.from.as_deref().map(day).transpose()?;
    let before = filters.before.as_deref().map(day).transpose()?;
    let mut query = QueryBuilder::<MySql>::new(sql(SUMMARY));
    query.push(" WHERE 1=1");
    if let Some(from) = from {
        query
            .push(" AND o.order_date>=")
            .push_bind(from.to_string());
    }
    if let Some(before) = before {
        query
            .push(" AND o.order_date<")
            .push_bind(before.to_string());
    }
    if let Some(customer) = filters.customer_id {
        query.push(" AND o.customer_id=").push_bind(customer);
    }
    if let Some(status) = filters.status {
        query.push(" AND o.status=").push_bind(status);
    }
    query
        .push(" ORDER BY o.order_date DESC, o.id DESC LIMIT ")
        .push_bind(u32::from(limit))
        .push(" OFFSET ")
        .push_bind(filters.offset.unwrap_or_default());
    let rows = query
        .build_query_as::<SummaryRow>()
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(summary)
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

async fn get_one(
    State(state): State<AppState>,
    _access: Access,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Order>, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let order = read(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(order))
}

async fn create(
    State(state): State<AppState>,
    access: Access,
    body: Result<Json<NewOrder>, JsonRejection>,
) -> Result<(StatusCode, Json<Order>), AppError> {
    let Json(input) = body.map_err(|_| invalid("Invalid order request"))?;
    let number = order_number(&input.number)?;
    let date = day(&input.order_date)?;
    let notes = notes(input.notes.as_deref())?;
    check_lines(&input.lines)?;
    let user = access.employee.user_id;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let active: Option<bool> = sqlx::query_scalar(&sql(
        "SELECT active FROM {prefix}customer WHERE id=? LOCK IN SHARE MODE",
    ))
    .bind(input.customer_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if active != Some(true) {
        return Err(AppError::Unprocessable {
            code: "INVALID_CUSTOMER",
            message: "Select an active customer".into(),
        });
    }
    validate_points(
        &mut tx,
        input.origin_pickup_point_id,
        input.destination_pickup_point_id,
    )
    .await?;
    // The employee who takes the order handles it, whatever its channel.
    let result = sqlx::query(&sql("INSERT INTO {prefix}customer_order
         (number,customer_id,order_date,channel,status,handled_by,notes,origin_pickup_point_id,destination_pickup_point_id,created_at,updated_at)
         VALUES (?,?,?,?,'registered',?,?,?,?,UTC_TIMESTAMP(),UTC_TIMESTAMP())"))
    .bind(&number)
    .bind(input.customer_id)
    .bind(date.to_string())
    .bind(input.channel.as_str())
    .bind(user)
    .bind(&notes)
    .bind(input.origin_pickup_point_id)
    .bind(input.destination_pickup_point_id)
    .execute(&mut *tx)
    .await
    .map_err(write_error)?;
    let id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted order ID".into()))?;
    insert_lines(&mut tx, id, &input.lines).await?;
    let after = read(&mut tx, id).await?;
    audit::record(
        &mut tx,
        user,
        "create",
        ENTITY,
        id,
        None,
        Some(json!(after)),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(after)))
}

async fn edit(
    State(state): State<AppState>,
    access: Access,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Changes>, JsonRejection>,
) -> Result<Json<Order>, AppError> {
    let Path(id) = path?;
    let Json(changes) = body.map_err(|_| invalid("Invalid order update"))?;
    let date = changes.order_date.as_deref().map(day).transpose()?;
    let new_notes = changes
        .notes
        .as_deref()
        .map(|value| notes(Some(value)))
        .transpose()?;
    if let Some(lines) = &changes.lines {
        check_lines(lines)?;
    }
    let user = access.employee.user_id;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock(&mut tx, id).await?;
    let before = read(&mut tx, id).await?;
    ensure_editable(&before.summary)?;
    let mut query = QueryBuilder::<MySql>::new(sql(
        "UPDATE {prefix}customer_order SET updated_at=UTC_TIMESTAMP(), row_version=row_version+1",
    ));
    if let Some(date) = date {
        query.push(",order_date=").push_bind(date.to_string());
    }
    if let Some(channel) = changes.channel {
        query.push(",channel=").push_bind(channel.as_str());
    }
    if let Some(notes) = new_notes {
        query.push(",notes=").push_bind(notes);
    }
    if changes.origin_pickup_point_id.is_some() || changes.destination_pickup_point_id.is_some() {
        let origin = changes
            .origin_pickup_point_id
            .unwrap_or(before.summary.origin_pickup_point_id);
        let destination = changes
            .destination_pickup_point_id
            .unwrap_or(before.summary.destination_pickup_point_id);
        validate_points(&mut tx, origin, destination).await?;
        let old_points = (
            before.summary.origin_pickup_point_id,
            before.summary.destination_pickup_point_id,
        );
        let new_points = (origin, destination);
        if old_points != new_points && !before.summary.shipments.is_empty() {
            crate::shipments::store_order::change_points(
                &mut tx,
                user,
                id,
                before.summary.customer.id,
                old_points,
                new_points,
            )
            .await?;
        }
        query
            .push(",origin_pickup_point_id=")
            .push_bind(origin)
            .push(",destination_pickup_point_id=")
            .push_bind(destination);
    }
    query
        .push(" WHERE id=")
        .push_bind(id)
        .build()
        .execute(&mut *tx)
        .await
        .map_err(write_error)?;
    if let Some(lines) = &changes.lines {
        sqlx::query(&sql("DELETE FROM {prefix}order_line WHERE order_id=?"))
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(write_error)?;
        insert_lines(&mut tx, id, lines).await?;
    }
    let after = read(&mut tx, id).await?;
    if after != before {
        audit::record(
            &mut tx,
            user,
            "update",
            ENTITY,
            id,
            Some(json!(before)),
            Some(json!(after)),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(after))
}

/// Orders are kept: deleting one cancels it.
async fn cancel(
    State(state): State<AppState>,
    access: Access,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock(&mut tx, id).await?;
    let before = read(&mut tx, id).await?;
    if before.summary.status == "cancelled" {
        tx.commit().await.map_err(database_error)?;
        return Ok(StatusCode::NO_CONTENT);
    }
    ensure_editable(&before.summary)?;
    sqlx::query(&sql(
        "UPDATE {prefix}customer_order SET status='cancelled', updated_at=UTC_TIMESTAMP(),
         row_version=row_version+1 WHERE id=?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    let after = read(&mut tx, id).await?;
    audit::record(
        &mut tx,
        access.employee.user_id,
        "delete",
        ENTITY,
        id,
        Some(json!(before)),
        Some(json!(after)),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Once logistics has it or its delivery note exists, the order is what
/// was delivered, so it can no longer change.
fn ensure_editable(order: &Summary) -> Result<(), AppError> {
    if order.status != "registered" || order.delivery_note_id.is_some() {
        return Err(AppError::Conflict {
            code: "ORDER_LOCKED",
            message: "Only a registered order without a delivery note can change",
        });
    }
    Ok(())
}

async fn lock(tx: &mut Tx<'_>, id: i32) -> Result<(), AppError> {
    sqlx::query_scalar::<_, i32>(&sql(
        "SELECT id FROM {prefix}customer_order WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Order"))?;
    Ok(())
}

pub(crate) async fn read(tx: &mut Tx<'_>, id: i32) -> Result<Order, AppError> {
    let row: SummaryRow = sqlx::query_as(&format!("{} WHERE o.id=?", sql(SUMMARY)))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Order"))?;
    let lines = sqlx::query_as::<_, (i32, i32, String, i32, i32, f64)>(&sql(
        "SELECT l.id, l.product_id, p.name, l.quantity, l.unit_price_cents, CAST(l.vat_rate AS DOUBLE)
         FROM {prefix}order_line l JOIN {prefix}product p ON p.id = l.product_id
         WHERE l.order_id=? ORDER BY l.id",
    ))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(
        |(id, product_id, product_name, quantity, unit_price_cents, vat_rate)| Line {
            id,
            product_id,
            product_name,
            quantity,
            unit_price_cents,
            vat_rate,
        },
    )
    .collect();
    Ok(Order {
        summary: summary(row)?,
        lines,
    })
}

/// The two optional points must be distinct and active. Lock them in ID
/// order so a change cannot race with deactivating either point.
pub(super) async fn validate_points(
    tx: &mut Tx<'_>,
    origin: Option<i32>,
    destination: Option<i32>,
) -> Result<(), AppError> {
    if origin.is_some() && origin == destination {
        return Err(AppError::Unprocessable {
            code: "ORDER_POINTS_EQUAL",
            message: "Choose different origin and destination pickup points".into(),
        });
    }
    let mut ids = [origin, destination];
    ids.sort_unstable();
    for id in ids.into_iter().flatten() {
        let active: Option<bool> = sqlx::query_scalar(&sql(
            "SELECT active FROM {prefix}pickup_point WHERE id=? FOR UPDATE",
        ))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
        if active != Some(true) {
            return Err(AppError::Unprocessable {
                code: "ORDER_POINT_UNAVAILABLE",
                message: "Choose an existing active pickup point".into(),
            });
        }
    }
    Ok(())
}

/// Acquire the order before its parcel, serializing progress of parcels
/// belonging to the same order and avoiding opposite lock order on delivery.
pub(crate) async fn lock_shipment_order(
    tx: &mut Tx<'_>,
    shipment_id: i32,
) -> Result<Option<(i32, String)>, AppError> {
    let order_id: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT order_id FROM {prefix}shipment WHERE id=? AND original_shipment_id IS NULL",
    ))
    .bind(shipment_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .flatten();
    let Some(order_id) = order_id else {
        return Ok(None);
    };
    let previous: String = sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}customer_order WHERE id=? FOR UPDATE",
    ))
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(Some((order_id, previous)))
}

/// The order's progress reflects all its original parcels, under the order
/// lock. Returning parcels never make a delivered order regress.
pub(crate) async fn update_shipment_progress(
    tx: &mut Tx<'_>,
    order_id: i32,
    previous: String,
    actor: i32,
) -> Result<(), AppError> {
    if matches!(
        previous.as_str(),
        "delivered" | "received" | "cancelled" | "returned"
    ) {
        return Ok(());
    }
    let statuses: Vec<Option<String>> = sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}v_shipment WHERE order_id=? AND original_shipment_id IS NULL LOCK IN SHARE MODE",
    )).bind(order_id).fetch_all(&mut **tx).await.map_err(database_error)?;
    let all = |allowed: &[&str]| {
        !statuses.is_empty()
            && statuses
                .iter()
                .all(|status| status.as_deref().is_some_and(|s| allowed.contains(&s)))
    };
    let next = if all(&["delivered"]) {
        "delivered"
    } else if all(&["out_for_delivery", "at_pickup_point", "delivered"]) {
        "out_for_delivery"
    } else if all(&[
        "in_warehouse",
        "assigned",
        "out_for_delivery",
        "at_pickup_point",
        "delivered",
    ]) {
        // The parcels have left the origin, so its point has handed them over.
        "shipped"
    } else {
        return Ok(());
    };
    if previous != next {
        sqlx::query(&sql("UPDATE {prefix}customer_order SET status=?,updated_at=UTC_TIMESTAMP(),row_version=row_version+1 WHERE id=?"))
            .bind(next).bind(order_id).execute(&mut **tx).await.map_err(database_error)?;
        audit::record(
            tx,
            actor,
            "update",
            ENTITY,
            order_id,
            Some(json!({"status":previous})),
            Some(json!({"status":next})),
        )
        .await?;
    }
    Ok(())
}

/// Each line keeps the price and VAT the product has today, so a later
/// price change does not alter an order already taken.
pub(crate) async fn insert_lines(
    tx: &mut Tx<'_>,
    order: i32,
    lines: &[NewLine],
) -> Result<(), AppError> {
    for line in lines {
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}order_line (order_id,product_id,quantity,unit_price_cents,vat_rate)
             SELECT ?, id, ?, price_cents, vat_rate FROM {prefix}product
             WHERE id=? AND active=1 AND price_cents IS NOT NULL LOCK IN SHARE MODE",
        ))
        .bind(order)
        .bind(line.quantity)
        .bind(line.product_id)
        .execute(&mut **tx)
        .await
        .map_err(write_error)?;
        if result.rows_affected() != 1 {
            return Err(AppError::Unprocessable {
                code: "INVALID_PRODUCT",
                message: format!("Product {} is not on sale", line.product_id),
            });
        }
    }
    Ok(())
}

/// An order whose number nobody types: the store's (`W-`) and the manual
/// ones (`M-`).
pub(crate) struct Numbered<'a> {
    pub prefix: &'static str,
    pub customer_id: i32,
    pub channel: &'static str,
    pub handled_by: Option<i32>,
    pub notes: Option<&'a str>,
}

/// Inserts a `registered` order numbered with its prefix and 16 random
/// characters, retried on the unlikely clash. Answers its id and number.
pub(crate) async fn insert_numbered(
    tx: &mut Tx<'_>,
    order: Numbered<'_>,
) -> Result<(i32, String), AppError> {
    for _ in 0..3 {
        let random = Uuid::new_v4().simple().to_string();
        let number = format!("{}{}", order.prefix, random[..16].to_ascii_uppercase());
        let result = sqlx::query(&sql("INSERT INTO {prefix}customer_order
             (number,customer_id,order_date,channel,status,handled_by,notes,created_at,updated_at)
             VALUES (?,?,UTC_DATE(),?,'registered',?,?,UTC_TIMESTAMP(),UTC_TIMESTAMP())"))
        .bind(&number)
        .bind(order.customer_id)
        .bind(order.channel)
        .bind(order.handled_by)
        .bind(order.notes)
        .execute(&mut **tx)
        .await;
        match result {
            Ok(result) => {
                let id = i32::try_from(result.last_insert_id())
                    .map_err(|_| AppError::Internal("Invalid inserted order ID".into()))?;
                return Ok((id, number));
            }
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()) => {}
            Err(error) => return Err(database_error(error)),
        }
    }
    Err(AppError::Internal(
        "Could not assign a unique order number".into(),
    ))
}

pub(crate) fn check_lines(lines: &[NewLine]) -> Result<(), AppError> {
    if lines.is_empty() || lines.len() > MAX_LINES {
        return Err(invalid("An order has between 1 and 100 lines"));
    }
    if lines
        .iter()
        .any(|line| !(1..=MAX_QUANTITY).contains(&line.quantity))
    {
        return Err(invalid("Quantities go from 1 to 1,000,000"));
    }
    Ok(())
}

fn order_number(value: &str) -> Result<String, AppError> {
    let number = value.trim();
    if number.is_empty()
        || number.len() > 20
        || !number
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(invalid(
            "The number has 1 to 20 letters, digits, '-', '_' or '.'",
        ));
    }
    Ok(number.to_owned())
}

fn day(value: &str) -> Result<NaiveDate, AppError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| invalid("Dates use the YYYY-MM-DD format"))
}

/// `None` when empty, so that a blank value clears the notes.
fn notes(value: Option<&str>) -> Result<Option<String>, AppError> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) if value.chars().count() <= 500 => Ok(Some(value.to_owned())),
        Some(_) => Err(invalid("The notes have at most 500 characters")),
    }
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Order database operation failed".into())
}

fn write_error(error: sqlx::Error) -> AppError {
    if let Some(database) = error.as_database_error() {
        if database.is_unique_violation() {
            return AppError::Conflict {
                code: "DUPLICATE_NUMBER",
                message: "An order with this number already exists",
            };
        }
        // A trigger refused it, for example a seller without an agreement.
        if database.code().as_deref() == Some("45000") {
            return AppError::Unprocessable {
                code: "ORDER_REJECTED",
                message: database.message().to_owned(),
            };
        }
    }
    database_error(error)
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(quantity: i32, count: usize) -> Vec<NewLine> {
        (0..count)
            .map(|_| NewLine {
                product_id: 1,
                quantity,
            })
            .collect()
    }

    #[test]
    fn checks_the_lines() {
        assert!(check_lines(&lines(3, 1)).is_ok());
        assert!(check_lines(&lines(MAX_QUANTITY, MAX_LINES)).is_ok());
        assert!(check_lines(&[]).is_err());
        assert!(check_lines(&lines(1, MAX_LINES + 1)).is_err());
        assert!(check_lines(&lines(0, 1)).is_err());
        assert!(check_lines(&lines(MAX_QUANTITY + 1, 1)).is_err());
    }

    #[test]
    fn checks_the_number_and_the_notes() {
        assert_eq!(
            order_number(" P-2026.001 ").ok().as_deref(),
            Some("P-2026.001")
        );
        for bad in ["", "P/1", "P 1", "123456789012345678901"] {
            assert!(order_number(bad).is_err(), "{bad}");
        }
        assert_eq!(notes(Some("  ")).ok(), Some(None));
        assert!(notes(Some(&"x".repeat(501))).is_err());
        assert!(day("2026-02-30").is_err());
    }

    #[test]
    fn only_a_registered_order_without_a_delivery_note_changes() {
        let mut order = Summary {
            id: 1,
            number: "P-1".into(),
            customer: CustomerRef {
                id: 1,
                name: "Ana".into(),
            },
            order_date: "2026-12-17".into(),
            channel: "phone".into(),
            status: "registered".into(),
            handled_by: Some(2),
            notes: None,
            base_cents: 0,
            tax_cents: 0,
            total_cents: 0,
            delivery_note_id: None,
            origin_pickup_point_id: None,
            destination_pickup_point_id: None,
            shipments: Vec::new(),
        };
        assert!(ensure_editable(&order).is_ok());
        order.delivery_note_id = Some(4);
        assert!(ensure_editable(&order).is_err());
        order.delivery_note_id = None;
        order.status = "in_logistics".into();
        assert!(ensure_editable(&order).is_err());
    }
}
