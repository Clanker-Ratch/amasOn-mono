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
    AppState,
    auth::CustomerAccess,
    error::AppError,
    events::EventBus,
    shipments::{prepaid, store_order},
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
    let amount = i32::try_from(order_total(&mut transaction, id).await?)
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
    .fetch_optional(transaction)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Store order"))?;
    Ok(Order {
        id,
        customer_id,
        registered,
        web,
    })
}

/// What the customer pays: the products with VAT plus the shipping of the
/// order's shipments with their VAT, because a store order always ships with
/// amaSón (PO, December 18, 2026).
async fn order_total(transaction: &mut MySqlConnection, id: i32) -> Result<i64, AppError> {
    let products: i64 = sqlx::query_scalar(&sql("SELECT o.total_cents
         FROM {prefix}v_customer_order o WHERE o.id = ?"))
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    let amounts: Vec<i32> = sqlx::query_scalar(&sql("SELECT amount_cents FROM {prefix}shipment
         WHERE order_id = ? AND original_shipment_id IS NULL"))
    .bind(id)
    .fetch_all(transaction)
    .await
    .map_err(database_error)?;
    Ok(products + amounts.into_iter().map(store_order::with_vat).sum::<i64>())
}

/// Sends a paid order to logistics: its shipments move to `paid`, so the
/// warehouse can receive them. Returns the events to dispatch after commit.
pub(super) async fn confirm_order(
    transaction: &mut MySqlConnection,
    events: &EventBus,
    order: Order,
    payment_id: i32,
    amount_cents: i32,
) -> Result<Vec<EventEnvelope>, AppError> {
    // Keep an authorised payment on record even if the order was cancelled
    // or changed while the customer was at the POS. It must not be fulfilled.
    if !order.web
        || !order.registered
        || order_total(transaction, order.id).await? != i64::from(amount_cents)
    {
        return Ok(Vec::new());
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
    };
    let mut staged = vec![EventBus::stage_store(&mut *transaction, event).await?];

    // A return of the order is a shipment of its own, with its own payment.
    let shipments: Vec<i32> = sqlx::query_scalar(&sql("SELECT id FROM {prefix}shipment
         WHERE order_id = ? AND original_shipment_id IS NULL ORDER BY id"))
    .bind(order.id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;
    for shipment_id in shipments {
        if prepaid::mark_paid(transaction, shipment_id).await? {
            staged.push(
                events
                    .stage(&mut *transaction, None, prepaid::paid_event(shipment_id))
                    .await?,
            );
        }
    }
    Ok(staged)
}

pub(super) async fn check_checkout(state: &AppState, payment_id: i32) -> Result<(), AppError> {
    let mut connection = state.database.acquire().await.map_err(database_error)?;
    let order: Option<(i32, i32)> =
        sqlx::query_as(&sql("SELECT o.id, p.amount_cents FROM {prefix}payment AS p
         JOIN {prefix}customer_order AS o ON o.id = p.order_id
         WHERE p.id = ? AND o.channel = 'web' AND o.status = 'registered'"))
        .bind(payment_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(database_error)?;
    let payable = match order {
        Some((id, amount)) => order_total(&mut connection, id).await? == i64::from(amount),
        None => false,
    };
    if !payable {
        return Err(not_payable(
            "The order changed after the payment link was created",
        ));
    }
    Ok(())
}

fn not_payable(message: &'static str) -> AppError {
    AppError::Conflict {
        code: "ORDER_NOT_PAYABLE",
        message,
    }
}
