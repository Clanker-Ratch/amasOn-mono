//! Payment for a persisted marketplace order. The checkout creates the order
//! before obtaining a Redsys link.

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
};
use domain::events::{DomainEvent, EventEnvelope};
use sqlx::MySqlConnection;

use super::{PaymentLink, PaymentTarget, configured, create_payment, database_error, redsys};
use crate::{
    AppState, auth::CustomerAccess, error::AppError, shipments::store_order, store::reservations,
    tables::sql,
};

pub(super) async fn payment_link(
    State(state): State<AppState>,
    customer: CustomerAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<PaymentLink>, AppError> {
    let Path(id) = path?;
    let config = configured(&state)?;
    let mut transaction = state.database.begin().await.map_err(database_error)?;
    let order = lock_order(&mut transaction, id).await?;
    if order.customer_id != customer.customer_id || !order.web {
        return Err(AppError::NotFound("Store order"));
    }
    if !order.registered {
        return Err(not_payable("Only registered orders can be paid"));
    }
    let amount = i32::try_from(order_total(&mut transaction, &order).await?)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or_else(|| not_payable("The order has no payable total"))?;

    let active: Option<(bool, i32, Option<String>)> = sqlx::query_as(&sql(
        "SELECT status = 'pending', amount_cents, redsys_reference FROM {prefix}payment
         WHERE order_id = ? AND active_key = 1 FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?;
    let reference = match active {
        Some((true, pending_amount, Some(reference)))
            if pending_amount == amount && redsys::valid_reference(&reference) =>
        {
            reference
        }
        Some(_) => return Err(not_payable("The order already has an active payment")),
        None => create_payment(&mut transaction, PaymentTarget::Order(id), amount, 1, None).await?,
    };
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(PaymentLink {
        url: config.checkout_url(&reference),
    }))
}

pub(super) struct Order {
    id: i32,
    customer_id: i32,
    registered: bool,
    web: bool,
    reservation: Option<reservations::Reservation>,
}

pub(super) async fn order_id(state: &AppState, payment_id: i32) -> Result<i32, AppError> {
    sqlx::query_scalar(&sql("SELECT order_id FROM {prefix}payment WHERE id = ?"))
        .bind(payment_id)
        .fetch_optional(&state.database)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Redsys payment"))
}

pub(super) async fn lock_order(
    transaction: &mut MySqlConnection,
    id: i32,
) -> Result<Order, AppError> {
    // Checkout and the callback both lock the order before its payment.
    let (customer_id, registered, web): (i32, bool, bool) = sqlx::query_as(&sql(
        "SELECT customer_id, status = 'registered', channel = 'web' FROM {prefix}customer_order
         WHERE id = ? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Store order"))?;
    Ok(Order {
        id,
        customer_id,
        registered,
        web,
        reservation: if web {
            reservations::read(transaction, id).await?
        } else {
            None
        },
    })
}

/// What the customer pays: the products with VAT plus the shipping of the
/// order's shipment with its VAT, because a store order always ships with
/// amaSón (PO, December 18, 2026).
async fn order_total(transaction: &mut MySqlConnection, order: &Order) -> Result<i64, AppError> {
    if let Some(reservation) = &order.reservation {
        return Ok(if reservation.payable {
            i64::from(reservation.total_cents)
        } else {
            0
        });
    }
    let (products, shipping): (i64, Option<i32>) = sqlx::query_as(&sql("SELECT o.total_cents,
           (SELECT s.amount_cents FROM {prefix}shipment s
            WHERE s.order_id = o.id AND s.original_shipment_id IS NULL ORDER BY s.id LIMIT 1)
         FROM {prefix}v_customer_order o WHERE o.id = ?"))
    .bind(order.id)
    .fetch_one(transaction)
    .await
    .map_err(database_error)?;
    Ok(products + shipping.map(store_order::with_vat).unwrap_or_default())
}

pub(super) async fn confirm_order(
    transaction: &mut MySqlConnection,
    order: Order,
    payment_id: i32,
    amount_cents: i32,
) -> Result<Option<EventEnvelope>, AppError> {
    // Keep an authorised payment on record even if the order was cancelled
    // or changed while the customer was at the POS. It must not be fulfilled.
    if !order.web
        || !order.registered
        || order_total(transaction, &order).await? != i64::from(amount_cents)
    {
        return Ok(None);
    }

    sqlx::query(&sql(
        "UPDATE {prefix}customer_order
         SET status = 'in_logistics', row_version = row_version + 1 WHERE id = ?",
    ))
    .bind(order.id)
    .execute(&mut *transaction)
    .await
    .map_err(database_error)?;
    let event = DomainEvent::PaymentConfirmed {
        order_id: order.id,
        payment_id,
        amount_cents,
        shipment_pending: order.reservation.is_some(),
    };
    crate::events::EventBus::stage_store(transaction, event)
        .await
        .map(Some)
}

pub(super) async fn check_checkout(state: &AppState, payment_id: i32) -> Result<(), AppError> {
    let id = order_id(state, payment_id).await?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let order = lock_order(&mut tx, id).await?;
    let amount: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT amount_cents FROM {prefix}payment WHERE id = ? AND status = 'pending' FOR UPDATE",
    ))
    .bind(payment_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let total = order_total(&mut tx, &order).await?;
    // A reservation past its deadline can still be settled by a notification,
    // but the customer must not be sent to Redsys again.
    let expired = order.reservation.as_ref().is_some_and(|r| !r.open);
    if !order.web
        || !order.registered
        || expired
        || total <= 0
        || amount.map(i64::from) != Some(total)
    {
        return Err(not_payable(
            "The order changed after the payment link was created",
        ));
    }
    if order.reservation.is_some() {
        reservations::mark_submitted(&mut tx, id).await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(())
}

pub(super) async fn decline_order(
    transaction: &mut MySqlConnection,
    order: Order,
) -> Result<(), AppError> {
    if order.reservation.is_some() {
        reservations::release(transaction, order.id, false).await?;
    }
    Ok(())
}

fn not_payable(message: &'static str) -> AppError {
    AppError::Conflict {
        code: "ORDER_NOT_PAYABLE",
        message,
    }
}
