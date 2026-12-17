//! amasOn HTTP and WebSocket API.

pub mod alerts;
mod applications;
mod audit;
pub mod auth;
pub mod credentials;
mod dashboard;
mod documents;
pub mod error;
pub mod events;
pub mod jwt;
mod login;
pub mod mail;
mod marketplace;
mod marketplace_supervision;
mod master_data;
mod orders;
pub mod payments;
mod pdf;
mod registration;
mod routing;
mod shipments;
pub mod state;
mod store;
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
        .merge(auth_service::sessions::routes(
            state.database.clone(),
            state.jwt.clone(),
        ))
        .merge(registration::routes())
        .merge(mail::routes())
        .merge(marketplace::routes())
        .merge(marketplace_supervision::routes())
        .merge(master_data::routes())
        .merge(orders::routes())
        .merge(shipments::routes())
        .merge(routing::routes())
        .merge(users::routes())
        .merge(audit::routes())
        .merge(documents::routes())
        .merge(payments::routes())
        .merge(store::routes())
        .merge(alerts::routes())
        .merge(applications::routes())
        .merge(dashboard::routes())
        .with_state(state.clone())
        // Outermost, so it sees the final status of every request.
        .layer(axum::middleware::from_fn_with_state(
            state,
            audit::process::capture_failures,
        ))
}
