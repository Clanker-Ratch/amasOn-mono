//! amasOn HTTP and WebSocket API.

pub mod auth;
pub mod error;
pub mod mail;
pub mod state;
pub mod tracking;

use axum::Router;

pub use state::AppState;

/// Builds the router with every module's routes. Each feature module adds
/// its routes here, so it can be added or removed on its own.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(tracking::routes())
        .merge(mail::routes())
        .with_state(state)
}
