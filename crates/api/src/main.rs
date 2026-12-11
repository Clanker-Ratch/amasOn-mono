use std::process::ExitCode;
use std::{env, io, time::Duration};

use api::{AppState, app};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::net::TcpListener;

/// Same address the simulator uses by default.
const DEFAULT_BIND_ADDR: &str = "127.0.0.1:3000";

#[tokio::main]
async fn main() -> ExitCode {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            eprintln!("Could not load local configuration");
            return ExitCode::FAILURE;
        }
    }

    let Some(token) = env::var("API_TRACKING_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
    else {
        eprintln!("API_TRACKING_TOKEN must be set (see .env.example)");
        return ExitCode::FAILURE;
    };
    let Ok(database_url) = env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL must be set (see .env.example)");
        return ExitCode::FAILURE;
    };
    let database = match connect_database(&database_url).await {
        Ok(database) => database,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    let addr = env::var("API_BIND_ADDR").unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_owned());
    let listener = match TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("could not listen on {addr}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("API listening on {addr}");

    match axum::serve(listener, app(AppState::new(token, database))).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("API stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn connect_database(database_url: &str) -> Result<PgPool, &'static str> {
    if !database_url.starts_with("postgres://") && !database_url.starts_with("postgresql://") {
        return Err("DATABASE_URL must use postgres:// or postgresql://");
    }

    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|_| "Could not connect to PostgreSQL. Check DATABASE_URL and the database service")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_a_non_postgres_url_before_connecting() {
        let error = connect_database("mysql://test:test@localhost/app")
            .await
            .unwrap_err();
        assert_eq!(error, "DATABASE_URL must use postgres:// or postgresql://");
    }

    #[tokio::test]
    async fn database_connection_errors_do_not_include_the_url() {
        let error = connect_database("postgresql://test:test@[invalid/app")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            "Could not connect to PostgreSQL. Check DATABASE_URL and the database service"
        );
    }
}
