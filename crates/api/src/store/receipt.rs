//! Customer-owned view of an order and its confirmed payment (PUB-07).

use axum::{
    Json, Router,
    extract::{Path, State, rejection::PathRejection},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use sqlx::{MySql, Transaction};

use crate::{
    AppState, auth::CustomerAccess, error::AppError, shipments::store_order::with_vat, tables::sql,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/store/orders/{id}", get(receipt))
}

#[derive(Serialize)]
struct Order {
    id: i32,
    number: String,
    status: String,
    total_cents: i64,
}

#[derive(Clone, Serialize)]
struct Shipment {
    tracking_code: String,
    amount_cents: i32,
}

#[derive(Serialize)]
struct Receipt {
    order: Order,
    shipment: Option<Shipment>,
    shipments: Vec<Shipment>,
    shipping_cents: i64,
    total_cents: i64,
    payment_status: Option<String>,
    payment_matches_total: bool,
}

async fn receipt(
    State(state): State<AppState>,
    customer: CustomerAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Response, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Restrict both the owner and channel before reading any shipment or payment details.
    let (number, status, products): (String, String, i64) = sqlx::query_as(&sql(
        "SELECT number, CAST(status AS CHAR), total_cents FROM {prefix}v_customer_order
         WHERE id = ? AND customer_id = ? AND channel = 'web'",
    ))
    .bind(id)
    .bind(customer.customer_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Store order"))?;
    let shipments: Vec<(String, i32)> = sqlx::query_as(&sql(
        "SELECT tracking_code, amount_cents FROM {prefix}shipment
         WHERE order_id = ? AND original_shipment_id IS NULL ORDER BY id",
    ))
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let shipments: Vec<Shipment> = shipments
        .into_iter()
        .map(|(tracking_code, amount_cents)| Shipment {
            tracking_code,
            amount_cents,
        })
        .collect();
    let shipment = shipments.first().cloned();
    let (shipping_cents, total_cents) = match frozen_totals(&mut tx, id).await? {
        Some(amounts) => amounts,
        None => {
            let shipping = shipments
                .iter()
                .map(|shipment| with_vat(shipment.amount_cents))
                .sum::<i64>();
            (shipping, products + shipping)
        }
    };
    // The active attempt takes precedence over earlier failed attempts. A collected
    // payment comes only from the verified Redsys notification, never the browser return.
    let payment: Option<(String, i32)> = sqlx::query_as(&sql(
        "SELECT CAST(status AS CHAR), amount_cents FROM {prefix}payment WHERE order_id = ?
         ORDER BY active_key DESC, id DESC LIMIT 1",
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let payment_matches_total = payment
        .as_ref()
        .is_some_and(|(_, amount)| i64::from(*amount) == total_cents);
    let payment_status = payment.map(|(status, _)| status);
    tx.commit().await.map_err(database_error)?;
    let mut response = Json(Receipt {
        order: Order {
            id,
            number,
            status,
            total_cents: total_cents - shipping_cents,
        },
        shipment,
        shipments,
        shipping_cents,
        total_cents,
        payment_status,
        payment_matches_total,
    })
    .into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    Ok(response)
}

/// Deferred fulfilment stores the frozen totals before a tracking code exists.
/// Older deployments and legacy orders have no snapshot and use the registered shipment.
async fn frozen_totals(
    tx: &mut Transaction<'_, MySql>,
    id: i32,
) -> Result<Option<(i64, i64)>, AppError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?)",
    ).bind(sql("{prefix}store_order_checkout")).fetch_one(&mut **tx).await.map_err(database_error)?;
    if !exists {
        return Ok(None);
    }
    sqlx::query_as(&sql(
        "SELECT shipping_cents, total_cents FROM {prefix}store_order_checkout WHERE order_id = ?",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Store order receipt database operation failed".into())
}
