//! Runs public tracking on the shipment service's database account.

use std::{env, io, process::ExitCode};

use shipments_api::public_tracking;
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
    let url =
        env::var("SHIPMENTS_DATABASE_URL").map_err(|_| "SHIPMENTS_DATABASE_URL must be set")?;
    let database = MySqlPoolOptions::new()
        .connect(&url)
        .await
        .map_err(|_| "Could not connect to the shipments database")?;
    let addr = env::var("SHIPMENTS_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3001".into());
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|_| "Could not bind the shipments service")?;
    axum::serve(listener, public_tracking::<()>(database))
        .await
        .map_err(|_| "The shipments service stopped")
}
