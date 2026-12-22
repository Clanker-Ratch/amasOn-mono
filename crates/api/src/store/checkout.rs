//! Checkout of the store cart (PUB-07). The cart lives in the browser; only
//! a logged-in customer turns it into an order (PO, December 17), and the
//! order creates its shipment through the shipments module.
//!
//! The order and its shipment wait in `registered` until they are paid. The
//! Redsys payment of a store order comes with PAG-01 (#53), which links
//! `payment` to the order.

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::seller_in_force;
use crate::{
    AppState, audit,
    auth::CustomerAccess,
    error::AppError,
    orders::{self, NewLine, Order},
    shipments::store_order::{self, OrderShipment},
    tables::sql,
};

/// Whether a product is for sale in the store, the condition of the
/// catalogue, with enough stock for the quantity.
const FOR_SALE: &str = concat!(
    "SELECT p.stock IS NULL OR p.stock>=? FROM {prefix}product p
    JOIN {prefix}collaborator c ON c.id=p.collaborator_id AND c.active=1
    WHERE p.id=? AND p.active=1 AND p.price_cents IS NOT NULL AND ",
    seller_in_force!(),
    " LOCK IN SHARE MODE"
);

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/store/orders", post(checkout))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cart {
    lines: Vec<NewLine>,
}

#[derive(Serialize)]
struct Placed {
    order: Order,
    shipment: Option<OrderShipment>,
    shipments: Vec<OrderShipment>,
    /// The shipping price with its VAT.
    shipping_cents: i64,
    /// The order's total with VAT plus the shipping with VAT: what the customer pays.
    total_cents: i64,
}

async fn checkout(
    State(state): State<AppState>,
    customer: CustomerAccess,
    body: Result<Json<Cart>, JsonRejection>,
) -> Result<(StatusCode, Json<Placed>), AppError> {
    let Json(cart) = body.map_err(|_| AppError::InvalidRequest("Invalid cart".into()))?;
    orders::check_lines(&cart.lines)?;
    check_unique(&cart.lines)?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    for line in &cart.lines {
        let enough: Option<bool> = sqlx::query_scalar(&sql(FOR_SALE))
            .bind(line.quantity)
            .bind(line.product_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database_error)?;
        match enough {
            None => {
                return Err(AppError::Unprocessable {
                    code: "PRODUCT_UNAVAILABLE",
                    message: format!("Product {} is no longer for sale", line.product_id),
                });
            }
            Some(false) => {
                return Err(AppError::Unprocessable {
                    code: "OUT_OF_STOCK",
                    message: format!("Not enough stock of product {}", line.product_id),
                });
            }
            Some(true) => {}
        }
    }
    let (id, _) = orders::insert_numbered(
        &mut tx,
        orders::Numbered {
            prefix: "W-",
            customer_id: customer.customer_id,
            channel: "web",
            handled_by: None,
            notes: None,
        },
    )
    .await?;
    orders::insert_lines(&mut tx, id, &cart.lines).await?;
    let shipments =
        store_order::register_sellers(&mut tx, customer.user_id, customer.customer_id, id).await?;
    let order = orders::read(&mut tx, id).await?;
    audit::record(
        &mut tx,
        customer.user_id,
        "create",
        "customer_order",
        id,
        None,
        Some(json!(order)),
    )
    .await?;
    let email: Option<String> =
        sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id=?"))
            .bind(customer.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database_error)?;
    let mut events = Vec::with_capacity(shipments.len());
    for shipment in &shipments {
        events.push(
            state
                .events
                .stage(
                    &mut *tx,
                    email.as_deref(),
                    store_order::registered_event(shipment),
                )
                .await?,
        );
    }
    tx.commit().await.map_err(database_error)?;
    for event in events {
        state.events.dispatch(event);
    }
    let shipping_cents = shipments
        .iter()
        .map(|shipment| store_order::with_vat(shipment.amount_cents))
        .sum::<i64>();
    let total_cents = order.total_cents() + shipping_cents;
    Ok((
        StatusCode::CREATED,
        Json(Placed {
            order,
            shipment: shipments.first().cloned(),
            shipments,
            shipping_cents,
            total_cents,
        }),
    ))
}

/// The cart adds up repeated products, so each product comes once.
fn check_unique(lines: &[NewLine]) -> Result<(), AppError> {
    let mut products: Vec<i32> = lines.iter().map(|line| line.product_id).collect();
    products.sort_unstable();
    if products.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(AppError::InvalidRequest(
            "Each product goes in one line".into(),
        ));
    }
    Ok(())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Store order database operation failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(product_id: i32) -> NewLine {
        NewLine {
            product_id,
            quantity: 1,
        }
    }

    #[test]
    fn each_product_comes_once() {
        assert!(check_unique(&[line(1), line(2)]).is_ok());
        assert!(check_unique(&[line(1), line(2), line(1)]).is_err());
    }
}
