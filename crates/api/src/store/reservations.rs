//! Finite stock reserved by the modular monolith until the store split.

use std::time::Duration;

use sqlx::{MySqlConnection, MySqlPool};

use crate::{error::AppError, events::EventBus, tables::sql};
use domain::events::DomainEvent;

/// Minutes a reservation stays held after the customer was sent to Redsys.
/// Redsys does not notify a payment page that the customer abandons, so
/// without this limit the stock of an abandoned payment would never return.
/// The window is far longer than a Redsys payment session, so a real
/// notification always arrives before it ends.
pub(crate) const SUBMITTED_HOLD_MINUTES: i32 = 60;

pub(crate) struct Reservation {
    pub total_cents: i32,
    /// Not released yet: a signed notification can still settle it.
    pub payable: bool,
    /// Also within its deadline: the customer may still be sent to Redsys.
    pub open: bool,
}

pub(crate) async fn create(
    tx: &mut MySqlConnection,
    order_id: i32,
    total_cents: i32,
    shipping_cents: i64,
    stock: &[(i32, i32)],
) -> Result<(), AppError> {
    let stock = serde_json::to_string(stock).map_err(|_| database_error())?;
    sqlx::query(&sql("INSERT INTO {prefix}store_order_checkout
         (order_id, total_cents, shipping_cents, reserved_stock, expires_at)
         VALUES (?, ?, ?, ?, TIMESTAMPADD(MINUTE, 30, UTC_TIMESTAMP()))"))
    .bind(order_id)
    .bind(total_cents)
    .bind(shipping_cents)
    .bind(stock)
    .execute(tx)
    .await
    .map_err(|_| database_error())?;
    Ok(())
}

/// Callers lock the order before inspecting its reservation or payments.
pub(crate) async fn read(
    tx: &mut MySqlConnection,
    order_id: i32,
) -> Result<Option<Reservation>, AppError> {
    let result: Result<Option<(i32, bool, bool)>, _> =
        sqlx::query_as(&sql("SELECT total_cents, released_at IS NULL,
                released_at IS NULL AND (expires_at > UTC_TIMESTAMP()
                  OR submitted_at > TIMESTAMPADD(MINUTE, -?, UTC_TIMESTAMP()))
         FROM {prefix}store_order_checkout WHERE order_id = ? FOR UPDATE"))
        .bind(SUBMITTED_HOLD_MINUTES)
        .bind(order_id)
        .fetch_optional(tx)
        .await;
    match result {
        Ok(row) => Ok(row.map(|(total_cents, payable, open)| Reservation {
            total_cents,
            payable,
            open,
        })),
        Err(error) if missing_table(&error) => Ok(None),
        Err(_) => Err(database_error()),
    }
}

pub(crate) async fn mark_submitted(
    tx: &mut MySqlConnection,
    order_id: i32,
) -> Result<(), AppError> {
    sqlx::query(&sql(
        "UPDATE {prefix}store_order_checkout SET submitted_at = COALESCE(submitted_at, UTC_TIMESTAMP())
         WHERE order_id = ?",
    ))
    .bind(order_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| database_error())?;
    Ok(())
}

/// Only invoked after a signed decline, when the reservation expires before
/// the payment was presented to Redsys, or when a presented payment got no
/// notification within the hold. The caller holds the order lock.
pub(crate) async fn release(
    tx: &mut MySqlConnection,
    order_id: i32,
    expired: bool,
) -> Result<(), AppError> {
    let stock: Option<String> = sqlx::query_scalar(&sql(
        "SELECT CAST(c.reserved_stock AS CHAR) FROM {prefix}store_order_checkout c
         WHERE c.order_id = ? AND c.released_at IS NULL
           AND (NOT ? OR (c.submitted_at IS NULL AND c.expires_at <= UTC_TIMESTAMP())
                OR (c.submitted_at <= TIMESTAMPADD(MINUTE, -?, UTC_TIMESTAMP())
                    AND NOT EXISTS (SELECT 1 FROM {prefix}payment p
                                    WHERE p.order_id = c.order_id AND p.status = 'collected')))
         FOR UPDATE",
    ))
    .bind(order_id)
    .bind(expired)
    .bind(SUBMITTED_HOLD_MINUTES)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| database_error())?;
    let Some(stock) = stock else { return Ok(()) };
    let stock: Vec<(i32, i32)> = serde_json::from_str(&stock).map_err(|_| database_error())?;
    for (product_id, quantity) in stock {
        sqlx::query(&sql(
            "UPDATE {prefix}product SET stock = stock + ? WHERE id = ?",
        ))
        .bind(quantity)
        .bind(product_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| database_error())?;
    }
    sqlx::query(&sql(
        "UPDATE {prefix}store_order_checkout SET released_at = UTC_TIMESTAMP() WHERE order_id = ?",
    ))
    .bind(order_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| database_error())?;
    sqlx::query(&sql(
        "UPDATE {prefix}customer_order SET status = 'cancelled', row_version = row_version + 1
         WHERE id = ? AND status = 'registered'",
    ))
    .bind(order_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| database_error())?;
    EventBus::stage_store(&mut *tx, DomainEvent::OrderReservationReleased { order_id }).await?;
    Ok(())
}

pub async fn start(database: MySqlPool, required: bool) -> Result<(), sqlx::Error> {
    match sqlx::query(&sql(
        "SELECT order_id FROM {prefix}store_order_checkout LIMIT 0",
    ))
    .execute(&database)
    .await
    {
        Ok(_) => {}
        Err(error) if !required && missing_table(&error) => return Ok(()),
        Err(error) => return Err(error),
    }
    tokio::spawn(async move {
        loop {
            if expire(&database).await.is_err() {
                eprintln!("Could not release all expired stock reservations");
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
    Ok(())
}

async fn expire(database: &MySqlPool) -> Result<(), AppError> {
    let ids: Vec<i32> =
        sqlx::query_scalar(&sql("SELECT c.order_id FROM {prefix}store_order_checkout c
         JOIN {prefix}customer_order o ON o.id = c.order_id
         WHERE o.status IN ('registered', 'cancelled') AND c.released_at IS NULL
           AND ((c.submitted_at IS NULL AND c.expires_at <= UTC_TIMESTAMP())
                OR c.submitted_at <= TIMESTAMPADD(MINUTE, -?, UTC_TIMESTAMP()))
         ORDER BY c.expires_at LIMIT 100"))
        .bind(SUBMITTED_HOLD_MINUTES)
        .fetch_all(database)
        .await
        .map_err(|_| database_error())?;
    for id in ids {
        let mut tx = database.begin().await.map_err(|_| database_error())?;
        let eligible: bool = sqlx::query_scalar(&sql(
            "SELECT status IN ('registered', 'cancelled') FROM {prefix}customer_order WHERE id = ? FOR UPDATE",
        ))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| database_error())?;
        if eligible {
            release(&mut tx, id, true).await?;
        }
        tx.commit().await.map_err(|_| database_error())?;
    }
    Ok(())
}

fn missing_table(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42S02")
}

fn database_error() -> AppError {
    AppError::Internal("Could not save or read the stock reservation".into())
}
