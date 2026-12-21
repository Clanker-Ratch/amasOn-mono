//! Runs public tracking on the shipment service's database account.

use std::{env, io, process::ExitCode};

use domain::{
    jetstream::{Broker, Environment},
    jwt::Jwt,
};
use shipments_api::{access, directory, fulfilment, public_routes, tracking};
use sqlx::mysql::MySqlPoolOptions;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), &'static str> {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err("Could not load local configuration"),
    }
    let table_prefix = env::var("DB_TABLE_PREFIX").map_err(|_| "DB_TABLE_PREFIX must be set")?;
    domain::tables::set_prefix(&table_prefix)?;
    let url = env::var("SHIPMENTS_DATABASE_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .map_err(|_| "DATABASE_URL must be set")?;
    let database = MySqlPoolOptions::new()
        .connect(&url)
        .await
        .map_err(|_| "Could not connect to the shipments database")?;
    let mut routes = public_routes::<()>(database.clone());
    if let Ok(nats_url) = env::var("NATS_URL")
        && !nats_url.is_empty()
    {
        let environment = match env::var("NATS_ENV").as_deref() {
            Ok("dev") => Environment::Dev,
            Ok("prod") if table_prefix.is_empty() => Environment::Prod,
            _ => return Err("Invalid JetStream environment for the shipments tables"),
        };
        let broker = Broker::connect(&nats_url, environment)
            .await
            .map_err(|_| "Could not connect the shipments service to JetStream")?;
        fulfilment::start(database.clone(), broker.clone())
            .await
            .map_err(|_| "Shipment fulfilment requires database migration 0025")?;
        directory::start(database.clone(), broker.clone())
            .await
            .map_err(|_| "Shipment directory requires database migration 0025")?;
        if let Ok(secret) = env::var("JWT_SECRET") {
            let jwt = Jwt::new(secret.as_bytes()).ok_or("JWT_SECRET must be at least 32 bytes")?;
            let revocations = access::start(&database, broker.clone())
                .await
                .map_err(|_| "Could not initialise shipment permission revocations")?;
            let sockets =
                tracking::TrackingState::new(database.clone(), jwt.clone(), revocations.clone());
            tracking::start(sockets.clone(), broker);
            routes = routes
                .merge(access::routes(database.clone(), jwt, revocations))
                .merge(tracking::routes(sockets));
        }
    }
    let addr = env::var("SHIPMENTS_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3001".into());
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|_| "Could not bind the shipments service")?;
    axum::serve(listener, routes)
        .await
        .map_err(|_| "The shipments service stopped")
}
