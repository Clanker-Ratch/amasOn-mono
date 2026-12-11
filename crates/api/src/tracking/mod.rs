//! Real-time vehicle tracking: positions in, live panel out.

mod handlers;

use axum::Router;
use axum::routing::get;

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ws/posiciones", get(handlers::positions))
        .route("/ws/seguimiento", get(handlers::tracking))
}
