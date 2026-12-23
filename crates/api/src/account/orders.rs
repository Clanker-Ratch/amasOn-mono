//! The customer's own orders, whatever the channel they were placed through.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderName, header},
    routing::get,
};
use serde::Serialize;

use super::{LIMIT, database_error};
use crate::{
    AppState, auth::CustomerAccess, error::AppError, shipments::store_order::with_vat, tables::sql,
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/account/orders", get(list))
}

#[derive(Serialize)]
struct CustomerOrder {
    id: i32,
    number: String,
    date: String,
    /// `web` orders have a receipt page; the others are billed by invoice.
    channel: String,
    status: String,
    total_cents: i64,
    tracking_code: Option<String>,
}

/// id, number, date, channel, status, products total, tracking code, shipping
/// without VAT and frozen total.
type Row = (
    i32,
    String,
    String,
    String,
    String,
    i64,
    Option<String>,
    Option<i32>,
    Option<i64>,
);

async fn list(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<([(HeaderName, &'static str); 1], Json<Vec<CustomerOrder>>), AppError> {
    // Deferred fulfilment keeps the totals of a web order before its shipment
    // exists. Not every deployment has that table (see `store::receipt`).
    let has_checkout: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.TABLES
         WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?)",
    )
    .bind(sql("{prefix}store_order_checkout"))
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    let (frozen, join) = if has_checkout {
        (
            "CAST(k.total_cents AS SIGNED)",
            "LEFT JOIN {prefix}store_order_checkout k ON k.order_id = o.id",
        )
    } else {
        ("CAST(NULL AS SIGNED)", "")
    };
    // The first shipment is the one the order was charged for; returns and
    // resends point back to it.
    let rows: Vec<Row> = sqlx::query_as(&sql(&format!(
        "SELECT o.id, o.number, CAST(o.order_date AS CHAR) AS date,
                CAST(o.channel AS CHAR) AS channel, CAST(o.status AS CHAR) AS status,
                CAST(o.total_cents AS SIGNED) AS products_cents,
                s.tracking_code, s.amount_cents, {frozen} AS frozen_total_cents
         FROM {{prefix}}v_customer_order o
         LEFT JOIN {{prefix}}shipment s ON s.id = (
             SELECT MIN(f.id) FROM {{prefix}}shipment f
             WHERE f.order_id = o.id AND f.original_shipment_id IS NULL)
         {join}
         WHERE o.customer_id = ?
         ORDER BY o.id DESC LIMIT ?"
    )))
    .bind(customer.customer_id)
    .bind(LIMIT)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let orders = rows
        .into_iter()
        .map(
            |(id, number, date, channel, status, products, tracking_code, amount, frozen)| {
                CustomerOrder {
                    id,
                    number,
                    date,
                    channel,
                    status,
                    total_cents: frozen.unwrap_or_else(|| products + amount.map_or(0, with_vat)),
                    tracking_code,
                }
            },
        )
        .collect();
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(orders)))
}
