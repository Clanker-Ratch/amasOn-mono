//! amasOn HTTP and WebSocket API.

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
pub mod payments;
mod pdf;
mod registration;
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
        .merge(registration::routes())
        .merge(mail::routes())
        .merge(master_data::routes())
        .merge(shipments::routes())
        .merge(users::routes())
        .merge(audit::routes())
        .merge(documents::routes())
        .merge(payments::routes())
        .with_state(state)
}
