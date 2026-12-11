use std::{env, io, time::Duration};

use axum::Router;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> io::Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(io::Error::other("Could not load local configuration")),
    }

    let database_url = env::var("DATABASE_URL")
        .map_err(|_| io::Error::other("Set DATABASE_URL before starting the API"))?;
    let _database = connect_database(&database_url).await?;

    let address = env::var("API_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let listener = TcpListener::bind(address).await?;
    println!("API listening on {}", listener.local_addr()?);
    axum::serve(listener, Router::new()).await
}

async fn connect_database(database_url: &str) -> io::Result<MySqlPool> {
    MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|_| {
            io::Error::other(
                "Could not connect to MySQL. Check DATABASE_URL and the database service",
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn database_connection_errors_do_not_include_the_url() {
        let error = connect_database("not-a-mysql-url").await.unwrap_err();

        assert_eq!(
            error.to_string(),
            "Could not connect to MySQL. Check DATABASE_URL and the database service"
        );
    }
}
