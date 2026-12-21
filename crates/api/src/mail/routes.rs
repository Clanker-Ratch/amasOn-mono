use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::get;
use domain::mail::MAX_ATTACHMENTS_TOTAL_BYTES;

use super::handlers;
use crate::AppState;

/// Every route needs a known employee (`CurrentUser`).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/messages",
            // Room for the files plus the message and the multipart framing.
            get(handlers::list)
                .post(handlers::send)
                .layer(DefaultBodyLimit::max(
                    MAX_ATTACHMENTS_TOTAL_BYTES + 1024 * 1024,
                )),
        )
        .route(
            "/api/v1/messages/{id}",
            get(handlers::get_one)
                .patch(handlers::update)
                .delete(handlers::delete),
        )
        .route(
            "/api/v1/messages/{id}/attachments/{attachment_id}",
            get(handlers::download),
        )
}
