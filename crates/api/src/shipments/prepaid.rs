//! Prepaid shipments without an account (ENV-05): quote, prepayment with a
//! pickup point and receipt. The customer is a guest identified by tax ID.
//!
//! Status flow: `registered` (waiting for the payment) then `paid` once the
//! gateway confirms it. A shipment that is `paid` and has a pickup point is
//! *awaiting drop-off* until the point receives it (ENV-06).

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
use uuid::Uuid;

use super::{
    NewShipment, RATE_COLUMNS, Rate, RateRow, ShipmentStatus, ShipmentType, Tx, database_error,
    insert, wire_time,
};
use crate::{
    AppState,
    error::AppError,
    payments::{PaymentError, PaymentRequest, PaymentStart},
    tables::sql,
};

/// Status shown to the customer while the point has not received the parcel.
const AWAITING_DROP_OFF: &str = "awaiting_drop_off";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/public/shipments/quote", post(quote))
        .route("/api/v1/public/shipments", post(prepay))
        .route("/api/v1/public/shipments/{code}/receipt", get(receipt))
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
    let rows = sqlx::query_as::<_, RateRow>(&sql(&format!(
        "SELECT {RATE_COLUMNS} FROM {{prefix}}rate WHERE active=1 AND type=? ORDER BY price_cents,id"
    )))
    .bind(request.kind.value())
    .fetch_all(executor)
    .await
    .map_err(database_error)?;
    rows.into_iter()
        .map(Rate::from)
        .find(|rate| rate.fits(request.weight_grams, request.sides()))
        .ok_or(AppError::Unprocessable {
            code: "NO_APPLICABLE_RATE",
            message: "No active rate fits this shipment".into(),
        })
}

async fn quote(
    State(state): State<AppState>,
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
struct Payer {
    name: String,
    email: String,
    tax_id: String,
    phone: Option<String>,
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
    pickup_point_id: i32,
    payer: Payer,
}

fn text_ok(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

fn email_ok(value: &str) -> bool {
    text_ok(value, 150)
        && !value.chars().any(char::is_whitespace)
        && value.split_once('@').is_some_and(|(local, host)| {
            !local.is_empty() && !host.is_empty() && !host.contains('@')
        })
}

impl Payer {
    /// Trims the contact data and checks it. The tax ID is stored in upper case.
    fn normalized(self) -> Result<Self, AppError> {
        let phone = self
            .phone
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let payer = Self {
            name: self.name.trim().to_owned(),
            email: self.email.trim().to_owned(),
            tax_id: self.tax_id.trim().to_ascii_uppercase(),
            phone,
        };
        let tax_id_ok = (5..=15).contains(&payer.tax_id.len())
            && payer
                .tax_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric());
        if !text_ok(&payer.name, 150)
            || !email_ok(&payer.email)
            || !tax_id_ok
            || payer
                .phone
                .as_deref()
                .is_some_and(|value| !text_ok(value, 20))
        {
            return Err(AppError::InvalidRequest("Invalid payer details".into()));
        }
        Ok(payer)
    }
}

/// Twelve digits, as Redsys accepts for an order number.
fn new_reference() -> String {
    format!("{:012}", Uuid::new_v4().as_u128() % 1_000_000_000_000)
}

/// The guest as a customer: an existing one with the same tax ID is reused
/// and left untouched, so a guest cannot change somebody else's data.
async fn guest_customer(tx: &mut Tx<'_>, payer: &Payer) -> Result<i32, AppError> {
    let existing: Option<(i32, i8)> = sqlx::query_as(&sql(
        "SELECT id,active FROM {prefix}customer WHERE tax_id=? FOR UPDATE",
    ))
    .bind(&payer.tax_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    match existing {
        Some((id, 1)) => Ok(id),
        Some(_) => Err(AppError::Unprocessable {
            code: "CUSTOMER_INACTIVE",
            message: "This customer cannot send parcels".into(),
        }),
        None => {
            let result = sqlx::query(&sql(
                "INSERT INTO {prefix}customer (type,tax_id,name,email,phone) VALUES ('individual',?,?,?,?)",
            ))
            .bind(&payer.tax_id)
            .bind(&payer.name)
            .bind(&payer.email)
            .bind(&payer.phone)
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
            i32::try_from(result.last_insert_id())
                .map_err(|_| AppError::Internal("Invalid customer ID".into()))
        }
    }
}

async fn prepay(
    State(state): State<AppState>,
    body: Result<Json<PrepaidRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid shipment request".into()))?;
    let payer = request.payer.normalized()?;
    let parcel = QuoteRequest {
        kind: request.kind,
        weight_grams: request.weight_grams,
        length_cm: request.length_cm,
        width_cm: request.width_cm,
        height_cm: request.height_cm,
    };
    parcel.validate()?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let point: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}pickup_point WHERE id=? AND active=1",
    ))
    .bind(request.pickup_point_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if point.is_none() {
        return Err(AppError::Unprocessable {
            code: "PICKUP_POINT_UNAVAILABLE",
            message: "The pickup point does not exist or is not active".into(),
        });
    }
    let rate = applicable_rate(&mut *tx, &parcel).await?;
    let customer_id = guest_customer(&mut tx, &payer).await?;

    let mut input = NewShipment {
        kind: request.kind,
        weight_grams: request.weight_grams,
        length_cm: request.length_cm,
        width_cm: request.width_cm,
        height_cm: request.height_cm,
        customer_id,
        sender_name: request.sender_name,
        sender_address: request.sender_address,
        recipient_name: request.recipient_name,
        recipient_phone: request.recipient_phone,
        recipient_email: request.recipient_email,
        recipient_address: request.recipient_address,
        recipient_postal_code: request.recipient_postal_code,
        recipient_city: request.recipient_city,
    };
    for contact in [&mut input.recipient_email, &mut input.recipient_phone] {
        *contact = contact
            .take()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
    }
    input.validate()?;

    let (id, tracking_code) = insert(&mut tx, None, &input, &rate, None).await?;
    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET pickup_point_id=? WHERE id=?",
    ))
    .bind(request.pickup_point_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,1,'registered',NULL,UTC_TIMESTAMP())",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    let reference = new_reference();
    sqlx::query(&sql(
        "INSERT INTO {prefix}payment (shipment_id,amount_cents,method,status,redsys_reference)
         VALUES (?,?,'redsys','pending',?)",
    ))
    .bind(id)
    .bind(rate.price_cents)
    .bind(&reference)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    // Starting the payment builds the request only; nothing leaves the server,
    // so a failure here still rolls back the whole shipment.
    let start = state
        .payments
        .start(&PaymentRequest {
            reference: &reference,
            amount_cents: rate.price_cents,
            description: "Prepaid shipment",
        })
        .map_err(|error| match error {
            PaymentError::Unavailable => AppError::Unavailable {
                code: "PAYMENT_UNAVAILABLE",
                message: "Payments are not available right now",
            },
            PaymentError::Failed => AppError::Unavailable {
                code: "PAYMENT_FAILED",
                message: "The payment could not be started",
            },
        })?;
    super::audit_guest(
        &mut tx,
        "create",
        id,
        json!({"tracking_code":tracking_code,"customer_id":customer_id,"rate_id":rate.id,
               "pickup_point_id":request.pickup_point_id,"status":"registered","amount_cents":rate.price_cents}),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    state.events.publish(
        None,
        DomainEvent::ShipmentRegistered {
            shipment_id: id as u64,
            tracking_code: tracking_code.clone(),
        },
    );

    let payment = match start {
        PaymentStart::Collected => {
            confirm_payment(&state, &reference).await?;
            json!({"status": "collected"})
        }
        PaymentStart::Redirect { url, fields } => {
            json!({"status": "pending", "redirect": {"url": url, "method": "POST", "fields": fields}})
        }
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "tracking_code": tracking_code,
            "amount_cents": rate.price_cents,
            "pickup_point_id": request.pickup_point_id,
            "payment": payment,
        })),
    ))
}

/// Marks the payment as collected and the shipment as `paid`. The Redsys
/// notification (#53) calls this once it has verified the signature. Calling
/// it again for a collected payment does nothing.
pub async fn confirm_payment(state: &AppState, reference: &str) -> Result<(), AppError> {
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let payment: Option<(i32, i32, String)> = sqlx::query_as(&sql(
        "SELECT id,shipment_id,CAST(status AS CHAR) FROM {prefix}payment
         WHERE redsys_reference=? AND shipment_id IS NOT NULL FOR UPDATE",
    ))
    .bind(reference)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let (payment_id, shipment_id, status) = payment.ok_or(AppError::NotFound("Payment"))?;
    match status.as_str() {
        "collected" => return Ok(()),
        "pending" => {}
        _ => {
            return Err(AppError::Conflict {
                code: "PAYMENT_NOT_PENDING",
                message: "The payment is not waiting for confirmation",
            });
        }
    }
    sqlx::query(&sql(
        "UPDATE {prefix}payment SET status='collected',paid_at=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(payment_id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;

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
    // A shipment cancelled while the customer was paying keeps its status;
    // the collected payment stays on record for a refund.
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
    super::audit_guest(
        &mut tx,
        "update",
        shipment_id,
        json!({"payment_id":payment_id,"payment":"collected","status": if moved {"paid"} else {"unchanged"}}),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    if moved {
        state.events.publish(
            None,
            DomainEvent::ShipmentStatusChanged {
                shipment_id: shipment_id as u64,
                from: ShipmentStatus::Registered.value().into(),
                to: ShipmentStatus::Paid.value().into(),
            },
        );
    }
    Ok(())
}

type ReceiptRow = (
    String,
    String,
    String,
    i32,
    String,
    Option<String>,
    String,
    String,
    String,
    String,
);

#[derive(Serialize)]
struct Receipt {
    tracking_code: String,
    /// What the customer shows at the pickup point.
    drop_off_code: String,
    status: String,
    amount_cents: i32,
    paid_at: String,
    recipient_city: String,
    pickup_point: Value,
}

async fn receipt(
    State(state): State<AppState>,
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
    // Only prepaid shipments have a pickup point and a payment.
    let row = sqlx::query_as::<_, ReceiptRow>(&sql(
        "SELECT s.tracking_code,s.qr_code,CAST(s.status AS CHAR) AS status,s.amount_cents,s.recipient_city,
                CAST(p.paid_at AS CHAR) AS paid_at,
                pp.name AS point_name,pp.address AS point_address,pp.postal_code AS point_postal_code,pp.city AS point_city
         FROM {prefix}v_shipment s
         JOIN {prefix}pickup_point pp ON pp.id=s.pickup_point_id
         JOIN {prefix}payment p ON p.shipment_id=s.id AND p.active_key=1
         WHERE s.tracking_code=? AND s.status IS NOT NULL",
    ))
    .bind(code)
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
        point_name,
        point_address,
        point_postal_code,
        point_city,
    ) = row;
    let status = ShipmentStatus::from_database(status)?;
    let Some(paid_at) = paid_at.filter(|_| status != ShipmentStatus::Registered) else {
        return Err(AppError::Conflict {
            code: "PAYMENT_PENDING",
            message: "The receipt is available once the payment is confirmed",
        });
    };
    let paid_at = wire_time(&paid_at)?;
    let shown = if status == ShipmentStatus::Paid {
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
            pickup_point: json!({"name":point_name,"address":point_address,
                "postal_code":point_postal_code,"city":point_city}),
        }),
    ))
}
