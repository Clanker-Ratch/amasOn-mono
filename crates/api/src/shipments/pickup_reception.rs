//! A pickup point receives a prepaid parcel (PTO-02): it records the weight
//! and size it measured and gets the data for the label.
//!
//! The price paid was calculated from the weight and size the customer
//! declared. The parcel is priced again with what the point measured. When
//! that price differs, the parcel only goes on if the customer agrees (PO,
//! December 16): the point asks the customer and sends the answer in
//! `customer_agrees`, so nothing is stored until it is known. If the real
//! price is higher, the difference becomes a second Redsys payment; if it is
//! lower, the response tells how much is owed back to the customer.
//!
//! Receiving ends the awaiting drop-off wait: the shipment moves from `paid`
//! to `in_warehouse`, the status from which logistics assigns it to a route.

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    routing::post,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ShipmentStatus, current_user, database_error,
    pickup_point::{OWN_POINTS, check_point, point_user},
    prepaid,
    status::{StatusUpdate, move_to},
};
use crate::{
    AppState, audit,
    auth::{CollaboratorAccess, EmployeeAccess},
    error::AppError,
    payments,
    tables::sql,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/pickup-point/receive", post(receive))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receive {
    /// Code the customer shows, printed on the receipt (`drop_off_code`).
    drop_off_code: String,
    weight_grams: i32,
    length_cm: i16,
    width_cm: i16,
    height_cm: i16,
    /// The customer's answer when the price changed; absent on the first call.
    customer_agrees: Option<bool>,
    /// A price confirmed by clients that display an explicit customer decision.
    accepted_price_cents: Option<i32>,
}

type ParcelRow = (
    i32,
    String,
    String,
    String,
    String,
    String,
    String,
    i32,
    String,
    Option<String>,
    String,
);

async fn receive(
    State(state): State<AppState>,
    employee: Result<EmployeeAccess, AppError>,
    collaborator: Result<CollaboratorAccess, AppError>,
    body: Result<Json<Receive>, JsonRejection>,
) -> Result<Json<Value>, AppError> {
    let user_id = point_user(employee, collaborator)?;
    let Json(request) =
        body.map_err(|_| AppError::InvalidRequest("Invalid parcel reception request".into()))?;
    let code = request.drop_off_code.trim();
    if code.is_empty()
        || code.chars().count() > 64
        || request.weight_grams <= 0
        || request.length_cm <= 0
        || request.width_cm <= 0
        || request.height_cm <= 0
    {
        return Err(AppError::InvalidRequest(
            "Invalid parcel reception request".into(),
        ));
    }

    let mut tx = state.database.begin().await.map_err(database_error)?;
    check_point(&mut *tx, user_id).await?;
    // A parcel of another point answers like an unknown one. The lock keeps
    // two receptions of the same parcel from both succeeding. An order's parcel
    // goes to its destination point by route: it is not dropped off there.
    let id: i32 = sqlx::query_scalar(&sql(&format!(
        "SELECT id FROM {{prefix}}shipment WHERE qr_code=? AND drop_off_pickup_point_id IN ({OWN_POINTS}) FOR UPDATE",
    )))
    .bind(code)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    let (
        _,
        tracking_code,
        status,
        recipient_name,
        recipient_address,
        recipient_postal_code,
        recipient_city,
        quoted_cents,
        kind,
        point_name,
        qr_code,
    ): ParcelRow = sqlx::query_as(&sql(
        "SELECT s.id,s.tracking_code,CAST(s.status AS CHAR),s.recipient_name,s.recipient_address,
                s.recipient_postal_code,s.recipient_city,s.amount_cents,CAST(r.type AS CHAR),pp.name,s.qr_code
         FROM {prefix}v_shipment s
         JOIN {prefix}rate r ON r.id=s.rate_id
         LEFT JOIN {prefix}pickup_point pp ON pp.id=s.pickup_point_id
         WHERE s.id=?",
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    match ShipmentStatus::from_database(status)? {
        ShipmentStatus::Paid => {}
        ShipmentStatus::Registered => {
            return Err(AppError::Conflict {
                code: "PAYMENT_PENDING",
                message: "The shipment is not paid yet",
            });
        }
        _ => {
            return Err(AppError::Conflict {
                code: "NOT_AWAITING_DROP_OFF",
                message: "The point already received this parcel",
            });
        }
    }

    let sides = [request.length_cm, request.width_cm, request.height_cm];
    let rate = prepaid::rate_for(&mut *tx, &kind, request.weight_grams, sides).await?;
    let difference = rate.price_cents - quoted_cents;
    // The tariff can change while the operator asks the customer. Request a
    // new decision whenever the amount they accepted is no longer current.
    let price_changed_since_confirmation = request.customer_agrees == Some(true)
        && request
            .accepted_price_cents
            .is_some_and(|accepted| accepted != rate.price_cents);
    if price_changed_since_confirmation || (difference != 0 && request.customer_agrees.is_none()) {
        return Ok(Json(json!({
            "result": "price_changed",
            "tracking_code": tracking_code,
            "quoted_cents": quoted_cents,
            "real_cents": rate.price_cents,
            "difference_cents": difference,
        })));
    }
    if request.customer_agrees == Some(false) {
        audit::record(
            &mut tx,
            user_id,
            "update",
            "shipment",
            id,
            None,
            Some(json!({"reception":"declined","quoted_cents":quoted_cents,
                "real_cents":rate.price_cents})),
        )
        .await?;
        tx.commit().await.map_err(database_error)?;
        return Ok(Json(json!({
            "result": "declined",
            "tracking_code": tracking_code,
        })));
    }

    let (old_weight, old_length, old_width, old_height): (i32, i16, i16, i16) = sqlx::query_as(
        &sql("SELECT weight_g,length_cm,width_cm,height_cm FROM {prefix}shipment WHERE id=?"),
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET weight_g=?,length_cm=?,width_cm=?,height_cm=?,rate_id=?,
         amount_cents=?,updated_at=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(request.weight_grams)
    .bind(request.length_cm)
    .bind(request.width_cm)
    .bind(request.height_cm)
    .bind(rate.id)
    .bind(rate.price_cents)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        user_id,
        "update",
        "shipment",
        id,
        Some(json!({"weight_grams":old_weight,"length_cm":old_length,"width_cm":old_width,
            "height_cm":old_height,"amount_cents":quoted_cents})),
        Some(json!({"weight_grams":request.weight_grams,"length_cm":request.length_cm,
            "width_cm":request.width_cm,"height_cm":request.height_cm,"amount_cents":rate.price_cents})),
    )
    .await?;

    // What the point measured stays apart from the quote that the shipment
    // keeps, with the customer's agreement when the price changed. The primary
    // key also stops two receptions of the same parcel.
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_reception
           (shipment_id,pickup_point_id,received_by,received_at,measured_weight_g,measured_length_cm,
            measured_width_cm,measured_height_cm,recalculated_amount_cents,customer_decision,decided_at)
         SELECT ?,drop_off_pickup_point_id,?,UTC_TIMESTAMP(),?,?,?,?,?,?,IF(? IS NULL,NULL,UTC_TIMESTAMP()) FROM {prefix}shipment WHERE id=?",
    ))
    .bind(id)
    .bind(user_id)
    .bind(request.weight_grams)
    .bind(request.length_cm)
    .bind(request.width_cm)
    .bind(request.height_cm)
    .bind((difference != 0).then_some(rate.price_cents))
    .bind((difference != 0).then_some("accepted"))
    .bind((difference != 0).then_some("accepted"))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;

    // The customer pays only what is still missing.
    let payment_url = if difference > 0 {
        let reference = prepaid::insert_payment(&mut tx, id, difference, 2).await?;
        Some(payments::checkout_url(&state, &reference)?)
    } else {
        None
    };
    let caller = current_user(&mut tx, user_id).await?;
    let received = ShipmentStatus::InWarehouse;
    let events = move_to(
        &mut tx,
        &state.events,
        &caller,
        id,
        &StatusUpdate::to_with_comment(received, "Received at the pickup point"),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    for event in events {
        state.events.dispatch(event);
    }

    Ok(Json(json!({
        "result": "received",
        "tracking_code": tracking_code,
        "status": received.value(),
        "amount_cents": rate.price_cents,
        "extra_payment_cents": difference.max(0),
        "payment_url": payment_url,
        "refund_cents": (-difference).max(0),
        // Everything the point prints on the label.
        "label": {
            "tracking_code": tracking_code,
            "qr_code": qr_code,
            "recipient_name": recipient_name,
            "recipient_address": recipient_address,
            "recipient_postal_code": recipient_postal_code,
            "recipient_city": recipient_city,
            "weight_grams": request.weight_grams,
            "length_cm": request.length_cm,
            "width_cm": request.width_cm,
            "height_cm": request.height_cm,
            "pickup_point": point_name,
        },
    })))
}
