//! Starts the independent public catalogue after the database team applied
//! its projection migration.

use std::{env, io, process::ExitCode};

use domain::jetstream::{Broker, Environment};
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
    let prefix = env::var("DB_TABLE_PREFIX").map_err(|_| "DB_TABLE_PREFIX must be set")?;
    domain::tables::set_prefix(&prefix)?;
    let database_url = env::var("PUBLIC_DATABASE_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .map_err(|_| "DATABASE_URL must be set")?;
    let database = MySqlPoolOptions::new()
        .connect(&database_url)
        .await
        .map_err(|_| "Could not connect to the public API database")?;
    let nats_url = env::var("NATS_URL").map_err(|_| "NATS_URL must be set for public-api")?;
    let environment = match env::var("NATS_ENV").as_deref() {
        Ok("dev") => Environment::Dev,
        Ok("prod") if prefix.is_empty() => Environment::Prod,
        _ => return Err("Invalid JetStream environment for the public-api tables"),
    };
    let broker = Broker::connect(&nats_url, environment)
        .await
        .map_err(|_| "Could not connect public-api to JetStream")?;
    public_api::products::start(database.clone(), broker)
        .await
        .map_err(|_| "Public catalogue requires database migration 0025")?;
    let bind = env::var("PUBLIC_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3002".into());
    let listener = TcpListener::bind(&bind)
        .await
        .map_err(|_| "Could not bind public-api")?;
    axum::serve(listener, public_api::catalogue::routes(database))
        .await
        .map_err(|_| "The public API stopped")
}
