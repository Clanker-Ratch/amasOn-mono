use std::env;
use std::process::ExitCode;

use api::{AppState, app};
use tokio::net::TcpListener;

/// Same address the simulator uses by default.
const DEFAULT_BIND_ADDR: &str = "127.0.0.1:3000";

#[tokio::main]
async fn main() -> ExitCode {
    let Some(token) = env::var("API_TRACKING_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
    else {
        eprintln!("API_TRACKING_TOKEN must be set (see .env.example)");
        return ExitCode::FAILURE;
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

    match axum::serve(listener, app(AppState::new(token))).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("API stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
