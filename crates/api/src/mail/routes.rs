use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post};
use domain::mail::MAX_ATTACHMENTS_TOTAL_BYTES;

use super::{allowlist, handlers, hook};
use crate::AppState;

/// Every route needs a known employee (`CurrentUser`), except the mail
/// server's own check, which carries its shared secret.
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
        .route(
            "/api/v1/mail/allowlist",
            get(allowlist::list).post(allowlist::add),
        )
        .route("/api/v1/mail/allowlist/{entry}", delete(allowlist::remove))
        .route("/api/v1/internal/mail-hook", post(hook::check))
}
