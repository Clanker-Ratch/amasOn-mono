//! amasOn HTTP and WebSocket API.

mod access_rules;
pub mod alerts;
mod applications;
mod audit;
pub mod auth;
mod auth_projection;
pub mod credentials;
mod dashboard;
mod documents;
pub mod error;
pub mod events;
pub mod ftp;
mod health;
pub mod jwt;
mod login;
pub mod mail;
mod marketplace;
mod marketplace_supervision;
mod master_data;
pub mod monitoring;
pub mod notifications;
mod orders;
pub mod payments;
mod pdf;
mod registration;
mod routing;
mod shipments;
mod simulator_routes;
pub mod state;
mod store;
pub mod tables;
pub mod tracking;
mod users;

use axum::Router;

pub use state::AppState;

/// Builds the router with every module's routes. Each feature module adds
/// its routes here, so it can be added or removed on its own.
fn auth_routes(state: &AppState) -> Router<AppState> {
    login::routes()
        .merge(auth_service::sessions::routes())
        .merge(registration::routes())
        .merge(users::routes())
        .merge(health::routes())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            audit::session::audit_sessions,
        ))
}

pub async fn await_auth_projection(database: &sqlx::MySqlPool) -> Result<(), &'static str> {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let ready = auth_projection::check_ready(database)
                .await
                .map_err(|_| "Could not check authentication projection")?;
            if ready {
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    })
    .await
    .map_err(|_| "The authentication projection is still being populated")?
}

pub fn auth_app(mut state: AppState) -> Router {
    state.auth_only = true;
    auth_routes(&state)
        .with_state(state.clone())
        .layer(axum::middleware::from_fn_with_state(
            state,
            audit::denied::audit_denials,
        ))
}

pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(tracking::routes())
        .merge(auth_routes(&state))
        .merge(mail::routes())
        .merge(marketplace::routes())
        .merge(marketplace_supervision::routes())
        .merge(master_data::routes())
        .merge(orders::routes())
        .merge(shipments::routes())
        .merge(routing::routes())
        .merge(simulator_routes::routes())
        .merge(audit::routes())
        .merge(documents::routes())
        .merge(payments::routes())
        .merge(store::routes())
        .merge(alerts::routes())
        .merge(applications::routes())
        .merge(dashboard::routes())
        .merge(notifications::routes())
        .merge(monitoring::routes())
        .merge(access_rules::routes())
        .with_state(state.clone())
        // Outermost, so they see the final status of every request.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            audit::process::capture_failures,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state,
            audit::denied::audit_denials,
        ))
}
