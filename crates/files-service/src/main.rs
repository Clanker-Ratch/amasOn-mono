//! Document storage service (ADR 0009, step 2).
//!
//! It validates its storage settings at start-up and stays up. Reacting to
//! `document.uploaded` and `document.deleted` needs the NATS consumer of
//! issue 281; until that lands the API keeps calling the `files_service`
//! library in process.

use std::process::ExitCode;

use files_service::Storage;

#[tokio::main]
async fn main() -> ExitCode {
    // Same rule as the API: a wrong setting stops the service at start.
    if let Err(message) = Storage::from_env() {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    println!("files-service ready: waiting for the event bus");
    match tokio::signal::ctrl_c().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("files-service stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
