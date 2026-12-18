//! Real-time vehicle tracking: positions in, live panel and driver alerts out.

mod deviation;
mod driver_alerts;
mod handlers;

pub use deviation::DeviationWatch;
pub(crate) use deviation::parse_geometry;

use axum::Router;
use axum::routing::get;

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ws/positions", get(handlers::positions))
        .route("/ws/tracking", get(handlers::tracking))
        .route("/ws/driver", get(handlers::driver))
}
