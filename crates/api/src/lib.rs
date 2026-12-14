//! amasOn HTTP and WebSocket API.

pub mod credentials;
pub mod events;
pub mod jwt;
mod login;
pub mod state;
pub mod tracking;

use axum::Router;

pub use state::AppState;

/// Builds the router with every module's routes.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(tracking::routes())
        .merge(login::routes())
        .with_state(state)
}
