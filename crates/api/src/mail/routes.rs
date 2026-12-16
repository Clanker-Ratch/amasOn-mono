use axum::Router;
use axum::routing::get;

use super::handlers;
use crate::AppState;

/// Every route needs a known employee (`CurrentUser`).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/messages", get(handlers::list).post(handlers::send))
        .route(
            "/api/v1/messages/{id}",
            get(handlers::get_one).patch(handlers::update),
        )
}
