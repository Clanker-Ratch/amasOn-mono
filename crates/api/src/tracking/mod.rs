//! Real-time vehicle tracking: positions in, live panel out.

mod deviation;
mod handlers;

pub use deviation::DeviationWatch;

use axum::Router;
use axum::routing::get;

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ws/positions", get(handlers::positions))
        .route("/ws/tracking", get(handlers::tracking))
}
