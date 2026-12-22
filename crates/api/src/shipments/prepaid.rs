//! Prepaid shipments of a logged-in customer (ENV-05): quote, prepayment
//! with a pickup point and receipt. Sending a parcel needs a customer
//! account (PO, December 17); the shipment belongs to that customer.
//!
//! The sender chooses how the parcel gets in: collected at their address, or
//! left at a drop-off point. Where it goes is independent: the recipient's
//! address, or a delivery point.
//!
//! Status flow: `registered` (waiting for the payment) then `paid` once the
//! Redsys notification confirms it (`payments::notification` calls
//! [`mark_paid`]). A shipment that is `paid` and has a drop-off point is
//! *awaiting drop-off* until the point receives it (ENV-06); one to be
//! collected waits for a route to pick it up.

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{StatusCode, header},
    routing::{get, post},
};
use domain::events::DomainEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::MySqlConnection;
use uuid::Uuid;

use super::{
    NewShipment, RATE_COLUMNS, Rate, RateRow, ShipmentStatus, ShipmentType, Tx, audit_system,
    check_points, current_user, database_error, insert, set_delivery_point, wire_time,
};
use crate::{AppState, audit, auth::CustomerAccess, error::AppError, payments, tables::sql};

/// Status shown to the customer while the point has not received the parcel.
pub(super) const AWAITING_DROP_OFF: &str = "awaiting_drop_off";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/shipments/prepaid/quote", post(quote))
        .route("/api/v1/shipments/prepaid", post(prepay))
        .route("/api/v1/shipments/prepaid/{code}/receipt", get(receipt))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteRequest {
    #[serde(rename = "type")]
    kind: ShipmentType,
    weight_grams: i32,
    length_cm: i16,
    width_cm: i16,
    height_cm: i16,
}

impl QuoteRequest {
    fn validate(&self) -> Result<(), AppError> {
        if self.weight_grams <= 0
            || self.length_cm <= 0
            || self.width_cm <= 0
            || self.height_cm <= 0
        {
            return Err(AppError::InvalidRequest("Invalid parcel details".into()));
        }
        Ok(())
    }

    fn sides(&self) -> [i16; 3] {
        [self.length_cm, self.width_cm, self.height_cm]
    }
}

/// The cheapest active rate whose weight and size limits fit the parcel.
async fn applicable_rate(
    executor: impl sqlx::MySqlExecutor<'_>,
    request: &QuoteRequest,
) -> Result<Rate, AppError> {
    rate_for(
        executor,
        request.kind.value(),
        request.weight_grams,
        request.sides(),
    )
    .await
}

/// Same as [`applicable_rate`] for a parcel measured at the pickup point,
/// whose type is the one stored with its rate.
pub(super) async fn rate_for(
    executor: impl sqlx::MySqlExecutor<'_>,
    kind: &str,
    weight_grams: i32,
    sides: [i16; 3],
) -> Result<Rate, AppError> {
    let rows = sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 AND type=? ORDER BY price_cents,id"
    )))
    .bind(kind)
    .fetch_all(executor)
    .await
    .map_err(database_error)?;
    rows.into_iter()
        .map(Rate::from)
        .find(|rate| rate.fits(weight_grams, sides))
        .ok_or(AppError::Unprocessable {
            code: "NO_APPLICABLE_RATE",
            message: "No active rate fits this shipment".into(),
        })
}

async fn quote(
    State(state): State<AppState>,
    _: CustomerAccess,
    body: Result<Json<QuoteRequest>, JsonRejection>,
) -> Result<Json<Value>, AppError> {
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid parcel details".into()))?;
    request.validate()?;
    let rate = applicable_rate(&state.database, &request).await?;
    Ok(Json(json!({"price_cents": rate.price_cents, "rate": rate})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrepaidRequest {
    #[serde(rename = "type")]
    kind: ShipmentType,
    weight_grams: i32,
    length_cm: i16,
    width_cm: i16,
    height_cm: i16,
    sender_name: String,
    sender_address: String,
    recipient_name: String,
    recipient_phone: Option<String>,
    recipient_email: Option<String>,
    recipient_address: String,
    recipient_postal_code: String,
    recipient_city: String,
    #[serde(default)]
    collect_at_sender: bool,
    drop_off_point_id: Option<i32>,
    delivery_point_id: Option<i32>,
    sender_postal_code: Option<String>,
    sender_city: Option<String>,
    /// Old name of `drop_off_point_id`, sent by the web until #589.
    pickup_point_id: Option<i32>,
}

/// Twelve digits, as Redsys accepts for an order number.
fn new_reference() -> String {
    format!("{:012}", Uuid::new_v4().as_u128() % 1_000_000_000_000)
}

async fn prepay(
    State(state): State<AppState>,
    customer: CustomerAccess,
    body: Result<Json<PrepaidRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid shipment request".into()))?;
    let parcel = QuoteRequest {
        kind: request.kind,
        weight_grams: request.weight_grams,
        length_cm: request.length_cm,
        width_cm: request.width_cm,
        height_cm: request.height_cm,
    };
    parcel.validate()?;
    let drop_off_point_id = match (request.drop_off_point_id, request.pickup_point_id) {
        (Some(new), Some(old)) if new != old => {
            return Err(AppError::InvalidRequest("Invalid shipment request".into()));
        }
        (new, old) => new.or(old),
    };
    // A prepaid parcel has to get in somehow; `validate` rejects both at once.
    if !request.collect_at_sender && drop_off_point_id.is_none() {
        return Err(AppError::InvalidRequest(
            "Choose home collection or a drop-off point".into(),
        ));
    }

    let mut input = NewShipment {
        kind: request.kind,
        weight_grams: request.weight_grams,
        length_cm: request.length_cm,
        width_cm: request.width_cm,
        height_cm: request.height_cm,
        customer_id: customer.customer_id,
        sender_name: request.sender_name,
        sender_address: request.sender_address,
        recipient_name: request.recipient_name,
        recipient_phone: request.recipient_phone,
        recipient_email: request.recipient_email,
        recipient_address: request.recipient_address,
        recipient_postal_code: request.recipient_postal_code,
        recipient_city: request.recipient_city,
        collect_at_sender: request.collect_at_sender,
        drop_off_point_id,
        delivery_point_id: request.delivery_point_id,
        sender_postal_code: request.sender_postal_code,
        sender_city: request.sender_city,
    };
    for contact in [&mut input.recipient_email, &mut input.recipient_phone] {
        *contact = contact
            .take()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
    }
    input.validate()?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    check_points(&mut tx, &input).await?;
    let rate = applicable_rate(&mut *tx, &parcel).await?;
    let owner = current_user(&mut tx, customer.user_id).await?;

    let (id, tracking_code) = insert(&mut tx, owner.id, &input, &rate, None).await?;
    let point_number = match input.delivery_point_id {
        Some(point_id) => Some(set_delivery_point(&mut tx, id, point_id).await?),
        None => None,
    };
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,1,'registered',?,UTC_TIMESTAMP())",
    ))
    .bind(id)
    .bind(owner.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    let reference = insert_payment(&mut tx, id, rate.price_cents, 1).await?;
    // Checked after the inserts only to build the link; a missing Redsys
    // configuration rolls everything back.
    let checkout_url = payments::checkout_url(&state, &reference)?;
    audit::record(
        &mut tx,
        owner.id,
        "create",
        "shipment",
        id,
        None,
        Some(json!({"tracking_code":tracking_code,"customer_id":customer.customer_id,"rate_id":rate.id,
               "collect_at_sender":input.collect_at_sender,"drop_off_point_id":input.drop_off_point_id,
               "delivery_point_id":input.delivery_point_id,"status":"registered","amount_cents":rate.price_cents})),
    )
    .await?;
    let event = state
        .events
        .stage(
            &mut *tx,
            Some(&owner.email),
            DomainEvent::ShipmentRegistered {
                shipment_id: id as u64,
                tracking_code: tracking_code.clone(),
            },
        )
        .await?;
    tx.commit().await.map_err(database_error)?;
    state.events.dispatch(event);
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "tracking_code": tracking_code,
            "amount_cents": rate.price_cents,
            "collect_at_sender": input.collect_at_sender,
            "drop_off_point_id": input.drop_off_point_id,
            "delivery_point_id": input.delivery_point_id,
            "point_number": point_number,
            "payment_url": checkout_url,
        })),
    ))
}

/// Pending Redsys payment of the shipment, with a unique 12-digit order number.
/// The first instalment is the prepayment; a second one asks for the price
/// difference found when the pickup point weighs the parcel.
pub(super) async fn insert_payment(
    tx: &mut Tx<'_>,
    shipment_id: i32,
    amount: i32,
    installment: i8,
) -> Result<String, AppError> {
    for _ in 0..3 {
        let reference = new_reference();
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}payment (shipment_id,amount_cents,method,installment_number,status,redsys_reference)
             VALUES (?,?,'redsys',?,'pending',?)",
        ))
        .bind(shipment_id)
        .bind(amount)
        .bind(installment)
        .bind(&reference)
        .execute(&mut **tx)
        .await;
        match result {
            Ok(_) => return Ok(reference),
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()) => {}
            Err(error) => return Err(database_error(error)),
        }
    }
    Err(AppError::Internal(
        "Could not allocate a payment reference".into(),
    ))
}

/// Moves a `registered` shipment to `paid`. Called inside the transaction of
/// the verified Redsys notification. Returns whether the status changed: a
/// shipment cancelled while the customer was paying keeps its status, and the
/// collected payment stays on record for a refund.
pub(crate) async fn mark_paid(
    tx: &mut MySqlConnection,
    shipment_id: i32,
) -> Result<bool, AppError> {
    // The shipment row serializes the writers before they pick the next sequence.
    let _: i32 = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}shipment WHERE id=? FOR UPDATE",
    ))
    .bind(shipment_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    let (sequence, current): (i32, String) = sqlx::query_as(&sql(
        "SELECT sequence,CAST(status AS CHAR) FROM {prefix}shipment_status_history
         WHERE shipment_id=? ORDER BY sequence DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(shipment_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    let moved = ShipmentStatus::from_database(current)? == ShipmentStatus::Registered;
    if moved {
        sqlx::query(&sql(
            "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
             VALUES (?,?,'paid',NULL,UTC_TIMESTAMP())",
        ))
        .bind(shipment_id)
        .bind(sequence + 1)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        sqlx::query(&sql(
            "UPDATE {prefix}shipment SET updated_at=UTC_TIMESTAMP() WHERE id=?",
        ))
        .bind(shipment_id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    audit_system(
        tx,
        "update",
        shipment_id,
        json!({"payment":"collected","status": if moved {"paid"} else {"unchanged"}}),
    )
    .await?;
    Ok(moved)
}

pub(crate) fn paid_event(shipment_id: i32) -> DomainEvent {
    DomainEvent::ShipmentStatusChanged {
        shipment_id: shipment_id as u64,
        from: ShipmentStatus::Registered.value().into(),
        to: ShipmentStatus::Paid.value().into(),
    }
}

/// Tracking code, QR code, status, amount, recipient city, payment time,
/// whether it is collected, sender address, postal code and city, and the
/// drop-off and delivery points as JSON.
type ReceiptRow = (
    String,
    String,
    String,
    i32,
    String,
    Option<String>,
    bool,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[derive(Serialize)]
struct Receipt {
    tracking_code: String,
    /// What the customer shows when handing the parcel over.
    drop_off_code: String,
    status: String,
    amount_cents: i32,
    paid_at: String,
    recipient_city: String,
    collect_at_sender: bool,
    sender_address: String,
    sender_postal_code: Option<String>,
    sender_city: Option<String>,
    drop_off_point: Value,
    delivery_point: Value,
    /// Copy of `drop_off_point`, the name the web reads until #589.
    pickup_point: Value,
}

/// A point built by `JSON_OBJECT` in the query; null when there is none.
fn point_value(json: Option<String>) -> Result<Value, AppError> {
    json.map_or(Ok(Value::Null), |text| {
        serde_json::from_str(&text)
            .map_err(|_| AppError::Internal("Invalid stored pickup point".into()))
    })
}

async fn receipt(
    State(state): State<AppState>,
    customer: CustomerAccess,
    code: Result<Path<String>, PathRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Receipt>), AppError> {
    let Path(code) = code.map_err(|_| AppError::NotFound("Shipment"))?;
    let code = code.trim().to_ascii_uppercase();
    if code.is_empty()
        || code.len() > 20
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(AppError::NotFound("Shipment"));
    }
    // Only the customer's own prepaid shipments have a way in and a payment.
    // A JSON_OBJECT of a missing row would hold nulls, hence the IF.
    let row = sqlx::query_as::<_, ReceiptRow>(&sql(
        "SELECT s.tracking_code,s.qr_code,CAST(s.status AS CHAR) AS status,s.amount_cents,s.recipient_city,
                CAST(p.paid_at AS CHAR) AS paid_at,
                s.collect_at_sender,s.sender_address,s.sender_postal_code,s.sender_city,
                IF(o.id IS NULL,NULL,JSON_OBJECT('name',o.name,'address',o.address,
                    'postal_code',o.postal_code,'city',o.city)) AS drop_off_point,
                IF(d.id IS NULL,NULL,JSON_OBJECT('name',d.name,'address',d.address,
                    'postal_code',d.postal_code,'city',d.city)) AS delivery_point
         FROM {prefix}v_shipment s
         LEFT JOIN {prefix}pickup_point o ON o.id=s.drop_off_pickup_point_id
         LEFT JOIN {prefix}pickup_point d ON d.id=s.pickup_point_id
         JOIN {prefix}payment p ON p.shipment_id=s.id AND p.active_key=1
         WHERE s.tracking_code=? AND s.customer_id=? AND s.status IS NOT NULL
           AND (s.collect_at_sender=1 OR s.drop_off_pickup_point_id IS NOT NULL)",
    ))
    .bind(code)
    .bind(customer.customer_id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let (
        tracking_code,
        qr_code,
        status,
        amount_cents,
        recipient_city,
        paid_at,
        collect_at_sender,
        sender_address,
        sender_postal_code,
        sender_city,
        drop_off_point,
        delivery_point,
    ) = row;
    let status = ShipmentStatus::from_database(status)?;
    let Some(paid_at) = paid_at.filter(|_| status != ShipmentStatus::Registered) else {
        return Err(AppError::Conflict {
            code: "PAYMENT_PENDING",
            message: "The receipt is available once the payment is confirmed",
        });
    };
    let paid_at = wire_time(&paid_at)?;
    let drop_off_point = point_value(drop_off_point)?;
    let shown = if status == ShipmentStatus::Paid && !collect_at_sender {
        AWAITING_DROP_OFF.to_owned()
    } else {
        status.value().to_owned()
    };
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(Receipt {
            tracking_code,
            drop_off_code: qr_code,
            status: shown,
            amount_cents,
            paid_at,
            recipient_city,
            collect_at_sender,
            sender_address,
            sender_postal_code,
            sender_city,
            pickup_point: drop_off_point.clone(),
            drop_off_point,
            delivery_point: point_value(delivery_point)?,
        }),
    ))
}
