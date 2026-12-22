use std::process::ExitCode;
use std::sync::Arc;
use std::{env, io, time::Duration};

use api::alerts::spawn_alert_writer;
use api::events::{InMemoryEventLog, JetStreamConfig, ServiceMode, spawn_recorder};
use api::geocoding::{Nominatim, spawn_geocoder};
use api::mail::{
    MailboxConfig, Mailboxes, SmtpConfig, SmtpTransport, StalwartMailboxes, spawn_account_sync,
};
use api::payments::RedsysConfig;
use api::{
    AppState, app, auth_app, await_auth_projection,
    credentials::active_simulator,
    jwt::{Jwt, Purpose},
    tables,
};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tokio::net::TcpListener;

/// Same address the simulator uses by default.
const DEFAULT_BIND_ADDR: &str = "127.0.0.1:3000";

/// Small on purpose: every process has its own pool on the shared server.
const DEFAULT_MAX_CONNECTIONS: u32 = 5;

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

    let Some(jwt) = env::var("JWT_SECRET")
        .ok()
        .and_then(|secret| Jwt::new(secret.as_bytes()))
    else {
        eprintln!("JWT_SECRET must contain at least 32 bytes (see .env.example)");
        return ExitCode::FAILURE;
    };
    let mut args = env::args().skip(1);
    let mut ftp_only = false;
    let (simulator_id, auth_only) = match (args.next(), args.next(), args.next()) {
        (None, None, None) => (None, false),
        (Some(flag), None, None) if flag == "--auth-service" => (None, true),
        (Some(flag), None, None) if flag == "--ftp-service" => {
            ftp_only = true;
            (None, false)
        }
        (Some(flag), Some(id), None) if flag == "--issue-simulator-token" => {
            match id.parse::<i32>().ok().filter(|id| *id > 0) {
                Some(id) => (Some(id), false),
                None => {
                    eprintln!("A positive service account ID is required");
                    return ExitCode::FAILURE;
                }
            }
        }
        _ => {
            eprintln!(
                "Usage: api [--auth-service | --ftp-service | --issue-simulator-token USER_ID]"
            );
            return ExitCode::FAILURE;
        }
    };
    let mode = if auth_only {
        ServiceMode::Authentication
    } else {
        match env::var("AUTH_SERVICE_MODE").as_deref() {
            Ok("auth") => ServiceMode::Authentication,
            Ok("bridge") => ServiceMode::ManagementBridge,
            Ok("monolith" | "") | Err(env::VarError::NotPresent) => ServiceMode::Monolith,
            _ => {
                eprintln!("AUTH_SERVICE_MODE must be monolith, bridge or auth");
                return ExitCode::FAILURE;
            }
        }
    };

    // The database has a single account for every service, so the auth
    // service only uses its own URL when one is set (see ADR 0009).
    let database_url = match mode {
        ServiceMode::Authentication => {
            env::var("AUTH_DATABASE_URL").or_else(|_| env::var("DATABASE_URL"))
        }
        _ => env::var("DATABASE_URL"),
    };
    let Ok(database_url) = database_url else {
        let setting = if mode == ServiceMode::Authentication {
            "AUTH_DATABASE_URL or DATABASE_URL"
        } else {
            "DATABASE_URL"
        };
        eprintln!("{setting} must be set (see .env.example)");
        return ExitCode::FAILURE;
    };
    // Required even when empty: a forgotten variable must not select prod.
    let Ok(table_prefix) = env::var("DB_TABLE_PREFIX") else {
        eprintln!("DB_TABLE_PREFIX must be set: dev_ in dev, empty in prod (see .env.example)");
        return ExitCode::FAILURE;
    };
    if let Err(message) = tables::set_prefix(&table_prefix) {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    let max_connections = match max_connections(env::var("DB_MAX_CONNECTIONS")) {
        Ok(max_connections) => max_connections,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let database = match connect_database(&database_url, max_connections).await {
        Ok(database) => database,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    if let Some(user_id) = simulator_id {
        if !matches!(active_simulator(&database, user_id).await, Ok(true)) {
            eprintln!("The service account must be active and have only tracking.positions.send");
            return ExitCode::FAILURE;
        }
        return match jwt.issue(user_id, Purpose::Simulator) {
            Ok(token) => {
                println!("{token}");
                ExitCode::SUCCESS
            }
            Err(_) => {
                eprintln!("Could not issue the simulator token");
                ExitCode::FAILURE
            }
        };
    }

    // The documents' FTPS server (#548): the same rules as the documents API,
    // over the same database and file storage.
    if ftp_only {
        return run_ftp(database).await;
    }

    let addr = env::var("API_BIND_ADDR").unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_owned());
    let listener = match TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("could not listen on {addr}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("API listening on {addr}");

    if mode == ServiceMode::Authentication {
        let config = match JetStreamConfig::from_env(&table_prefix) {
            Ok(Some(config)) if config.registration_enabled() => config,
            _ => {
                eprintln!("The auth service requires JetStream registration");
                return ExitCode::FAILURE;
            }
        };
        let mut state = AppState::new(jwt, database);
        state.events = state.events.with_durable_registration().for_service(mode);
        if let Err(message) = config
            .start_for(state.database.clone(), state.events.clone(), mode)
            .await
        {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        if let Err(message) = await_auth_projection(&state.database).await {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        return match axum::serve(listener, auth_app(state)).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("The auth service stopped: {error}");
                ExitCode::FAILURE
            }
        };
    }

    let redsys = match RedsysConfig::from_env() {
        Ok(redsys) => redsys,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let state = match AppState::new(jwt, database)
        .with_redsys(redsys)
        .with_configured_document_storage()
    {
        Ok(state) => state,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let state = match SmtpConfig::from_env().and_then(|config| match config {
        Some(config) => {
            let transport = SmtpTransport::new(&config)?;
            Ok(state.with_mail_transport(Arc::new(transport)))
        }
        None => {
            println!("MAIL_SMTP_HOST is not set: external mail is off");
            Ok(state)
        }
    }) {
        Ok(state) => state,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    // Every employee's mail is in their own mailbox on the mail server
    // (ADR 0011): without one, the mail routes answer 503.
    let state = match MailboxConfig::from_env() {
        Ok(Some(config)) => {
            let addresses = config.addresses.clone();
            let mailboxes: Arc<dyn Mailboxes> = Arc::new(StalwartMailboxes::new(config));
            // Employees open their mailbox with their login password (#551).
            spawn_account_sync(state.database.clone(), mailboxes.clone(), addresses.clone());
            let state = state.with_mailboxes(mailboxes, addresses);
            // The server asks the API about every outside recipient and sender
            // (#552). A short secret would be guessable from the Internet.
            match std::env::var("MAIL_HOOK_SECRET") {
                Ok(secret) if secret.len() >= 32 => state.with_mail_hook_secret(secret),
                Ok(_) => {
                    eprintln!("MAIL_HOOK_SECRET must have at least 32 characters");
                    return ExitCode::FAILURE;
                }
                Err(_) => {
                    println!("MAIL_HOOK_SECRET is not set: the mail server applies no allowlist");
                    state
                }
            }
        }
        Ok(None) => {
            println!("MAIL_ADMIN_URL is not set: internal mail is off");
            state
        }
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let mut state = state;
    match JetStreamConfig::from_env(&table_prefix) {
        Ok(Some(config)) => {
            state.events = if config.registration_enabled() {
                state.events.with_durable_registration().for_service(mode)
            } else {
                state.events.with_outbox()
            };
            if let Err(message) = config
                .start_for(state.database.clone(), state.events.clone(), mode)
                .await
            {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        }
        Ok(None) if mode != ServiceMode::Monolith => {
            eprintln!("The authentication bridge requires JetStream");
            return ExitCode::FAILURE;
        }
        Ok(None) => {
            spawn_recorder(&state.events, Arc::new(InMemoryEventLog::default()));
            spawn_alert_writer(&state.events, state.database.clone());
        }
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    }

    // Without a server, shipments are saved with no coordinates.
    match env::var("NOMINATIM_URL") {
        Ok(url) if !url.is_empty() => match Nominatim::new(&url) {
            Ok(nominatim) => {
                spawn_geocoder(&state.events, state.database.clone(), Arc::new(nominatim));
            }
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        },
        _ => println!("NOMINATIM_URL is not set: addresses are not geocoded"),
    }

    match axum::serve(listener, app(state)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("API stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

fn max_connections(setting: Result<String, env::VarError>) -> Result<u32, &'static str> {
    match setting {
        Err(env::VarError::NotPresent) => Some(DEFAULT_MAX_CONNECTIONS),
        Ok(value) => value.parse().ok().filter(|size| *size > 0),
        Err(env::VarError::NotUnicode(_)) => None,
    }
    .ok_or("DB_MAX_CONNECTIONS must be a whole number greater than 0")
}

async fn connect_database(
    database_url: &str,
    max_connections: u32,
) -> Result<MySqlPool, &'static str> {
    if !database_url.starts_with("mysql://") {
        return Err("DATABASE_URL must use mysql:// for MariaDB");
    }

    MySqlPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|_| "Could not connect to MariaDB. Check DATABASE_URL and the database service")
}

async fn run_ftp(database: MySqlPool) -> ExitCode {
    let storage = match files_service::Storage::from_env() {
        Ok(storage) => storage,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let config = match api::ftp::FtpConfig::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    match &config.tls {
        None => {
            println!("FTP_TLS_CERT is not set: the FTP server accepts plain FTP (local use only)")
        }
        Some((cert, key)) => {
            // On a new VM the updater copies Caddy's certificate a few minutes
            // after the first start: wait for it instead of failing in a loop.
            while !(cert.is_file() && key.is_file()) {
                println!("Waiting for the FTPS certificate at {}", cert.display());
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
            spawn_certificate_watch(cert.clone());
        }
    }
    let server = match api::ftp::server(database, storage, &config) {
        Ok(server) => server,
        Err(message) => {
            eprintln!("could not start the FTP server: {message}");
            return ExitCode::FAILURE;
        }
    };
    println!("FTP listening on {}", config.bind);
    match server.listen(config.bind.clone()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("FTP server stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

/// libunftp loads the certificate once. When Caddy renews it (about every 60
/// days) and the updater copies the new one, the process exits so that
/// Compose starts it again with the new certificate.
fn spawn_certificate_watch(cert: std::path::PathBuf) {
    let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let loaded = modified(&cert);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(300)).await;
            if modified(&cert) != loaded {
                println!("FTPS certificate renewed: restarting");
                std::process::exit(1);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pool_keeps_its_default_size_when_it_is_not_set() {
        assert_eq!(max_connections(Err(env::VarError::NotPresent)), Ok(5));
    }

    #[test]
    fn the_pool_size_can_be_set() {
        assert_eq!(max_connections(Ok("20".to_owned())), Ok(20));
    }

    #[test]
    fn an_invalid_pool_size_is_rejected() {
        for value in ["", "0", "-1", "2.5", "many", "4294967296"] {
            assert_eq!(
                max_connections(Ok(value.to_owned())),
                Err("DB_MAX_CONNECTIONS must be a whole number greater than 0"),
                "{value:?}"
            );
        }
    }

    #[tokio::test]
    async fn rejects_a_non_mysql_url_before_connecting() {
        let error = connect_database("postgresql://test:test@localhost/app", 1)
            .await
            .unwrap_err();
        assert_eq!(error, "DATABASE_URL must use mysql:// for MariaDB");
    }

    #[tokio::test]
    async fn database_connection_errors_do_not_include_the_url() {
        let error = connect_database("mysql://test:test@[invalid/app", 1)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            "Could not connect to MariaDB. Check DATABASE_URL and the database service"
        );
    }
}
