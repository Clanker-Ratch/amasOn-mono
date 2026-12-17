//! Marketplace area. It has its own module so it can be removed without
//! touching logistics (specification, "Marketplace and collaborators").

mod agreements;
mod payouts;

use axum::Router;

use crate::AppState;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .merge(agreements::routes())
        .merge(payouts::routes())
}
