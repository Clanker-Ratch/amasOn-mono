//! *My account* (PUB-03): the customer's orders, invoices and details. Every
//! route takes [`crate::auth::CustomerAccess`], so a customer only reaches
//! their own data. Shipments and the delivery address live with their modules.

use axum::Router;

use crate::{AppState, error::AppError};

mod invoices;
mod orders;
mod profile;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .merge(orders::routes())
        .merge(invoices::routes())
        .merge(profile::routes())
}

/// The latest rows only: the page has no pagination.
const LIMIT: i64 = 100;

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Customer account database operation failed".into())
}
