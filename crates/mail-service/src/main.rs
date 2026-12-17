//! Mail service (ADR 0009, step 2).
//!
//! It validates its SMTP and IMAP settings at start-up and stays up. Sending
//! on `mail.send` and publishing `mail.received` need the NATS consumer of
//! issue 281, and storing incoming mail needs the `message` columns that the
//! database team adds (ADR 0009, Consequences). Until then the API keeps
//! calling the `mail_service` library in process.

use std::process::ExitCode;

use mail_service::{ImapConfig, SmtpConfig};

#[tokio::main]
async fn main() -> ExitCode {
    // Same rule as the API: a wrong setting stops the service at start.
    if let Err(message) = SmtpConfig::from_env() {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    if let Err(message) = ImapConfig::from_env() {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    println!("mail-service ready: waiting for the event bus");
    match tokio::signal::ctrl_c().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mail-service stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
