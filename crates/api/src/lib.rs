//! amasOn HTTP and WebSocket API.

mod activity;
mod audit;
pub mod auth;
pub mod credentials;
mod documents;
pub mod error;
pub mod events;
pub mod jwt;
mod login;
pub mod mail;
mod master_data;
mod pdf;
mod shipments;
pub mod state;
pub mod tables;
pub mod tracking;
mod users;

use axum::Router;

pub use state::AppState;

/// Builds the router with every module's routes. Each feature module adds
/// its routes here, so it can be added or removed on its own.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(tracking::routes())
        .merge(login::routes())
        .merge(mail::routes())
        .merge(master_data::routes())
        .merge(shipments::routes())
        .merge(users::routes())
        .merge(audit::routes())
        .merge(activity::routes())
        .merge(documents::routes())
        .with_state(state.clone())
        // Outermost, so it sees the final status of every request.
        .layer(axum::middleware::from_fn_with_state(
            state,
            activity::capture_failures,
        ))
}
