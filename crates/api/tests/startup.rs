//! Runs the `api` binary to check that a wrong configuration stops it with a
//! clear message instead of starting half configured. Nothing here sends a
//! request: the tests that need a database only connect to it.

use std::{
    env,
    process::{Command, Output},
};

/// The stable end of the usage line: new flags are added before it.
const USAGE: &str = "--issue-simulator-token USER_ID]";

const SECRET: &str = "amason-isolated-integration-test-key";

/// The binary in an empty directory, so that no local `.env` is read, and
/// with a clean environment apart from what each test sets.
fn api(vars: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_api"));
    command.current_dir(env::temp_dir()).args(args);
    for name in [
        "JWT_SECRET",
        "DATABASE_URL",
        "DB_TABLE_PREFIX",
        "API_BIND_ADDR",
        "REDSYS_MERCHANT_CODE",
        "REDSYS_TERMINAL",
        "REDSYS_SIGNING_KEY",
        "REDSYS_PUBLIC_ORIGIN",
        "DOCUMENT_STORAGE_BACKEND",
        "MAIL_SMTP_HOST",
        "MAIL_IMAP_HOST",
        "NATS_URL",
        "NATS_ENV",
        "AUTH_SERVICE_MODE",
        "AUTH_DATABASE_URL",
        "AUTH_JETSTREAM_REGISTRATION",
    ] {
        command.env_remove(name);
    }
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().unwrap()
}

fn fails_with(vars: &[(&str, &str)], args: &[&str], message: &str) {
    let output = api(vars, args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "it started: {stderr}");
    assert!(
        stderr.contains(message),
        "expected {message:?}, got {stderr:?}"
    );
    // Configuration errors never echo secrets or the database URL.
    assert!(!stderr.contains(SECRET), "the secret leaked: {stderr}");
    assert!(
        !stderr.contains("test:test"),
        "credentials leaked: {stderr}"
    );
}

#[test]
fn it_needs_a_jwt_secret_of_at_least_32_bytes() {
    fails_with(&[], &[], "JWT_SECRET must contain at least 32 bytes");
    fails_with(
        &[("JWT_SECRET", "too-short")],
        &[],
        "JWT_SECRET must contain at least 32 bytes",
    );
}

#[test]
fn it_only_accepts_the_simulator_token_flag_with_a_positive_id() {
    let vars = [("JWT_SECRET", SECRET)];
    fails_with(&vars, &["--bogus"], USAGE);
    fails_with(&vars, &["--issue-simulator-token"], USAGE);
    fails_with(&vars, &["--issue-simulator-token", "1", "extra"], USAGE);
    for id in ["0", "-3", "abc", ""] {
        fails_with(
            &vars,
            &["--issue-simulator-token", id],
            "A positive service account ID is required",
        );
    }
}

#[test]
fn the_authentication_service_falls_back_to_the_shared_database_account() {
    let vars = [("JWT_SECRET", SECRET), ("DB_TABLE_PREFIX", "dev_")];
    let missing = "AUTH_DATABASE_URL or DATABASE_URL must be set";
    fails_with(&vars, &["--auth-service"], missing);
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "dev_"),
            ("AUTH_SERVICE_MODE", "auth"),
        ],
        &[],
        missing,
    );
    // With only DATABASE_URL set, startup gets past the setting and reaches
    // the URL check: a single account serves every service.
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "dev_"),
            ("DATABASE_URL", "postgres://example/app"),
        ],
        &["--auth-service"],
        "DATABASE_URL must use mysql://",
    );
}

#[test]
fn an_unknown_service_mode_is_refused() {
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "dev_"),
            ("DATABASE_URL", "mysql://test:test@[invalid/app"),
            ("AUTH_SERVICE_MODE", "everything"),
        ],
        &[],
        "AUTH_SERVICE_MODE must be monolith, bridge or auth",
    );
}

#[test]
fn it_needs_the_database_url_and_a_mysql_one() {
    let vars = [("JWT_SECRET", SECRET), ("DB_TABLE_PREFIX", "dev_")];
    fails_with(&vars, &[], "DATABASE_URL must be set");
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "dev_"),
            ("DATABASE_URL", "postgres://test:test@localhost/app"),
        ],
        &[],
        "DATABASE_URL must use mysql://",
    );
}

#[test]
fn it_never_defaults_the_table_prefix() {
    // A forgotten variable must not select the production tables.
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DATABASE_URL", "mysql://test:test@[invalid/app"),
        ],
        &[],
        "DB_TABLE_PREFIX must be set",
    );
}

#[test]
fn an_unreachable_database_stops_it_without_leaking_the_url() {
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "dev_"),
            ("DATABASE_URL", "mysql://test:test@[invalid/app"),
        ],
        &[],
        "Could not connect to MariaDB",
    );
}

/// A database that answers, to reach the checks that come after connecting.
fn database() -> Option<String> {
    env::var("AUTH_TEST_DATABASE_URL").ok()
}

#[test]
#[ignore = "requires a disposable MariaDB database named amason_auth_test"]
fn it_refuses_a_simulator_token_for_an_account_that_is_not_a_service() {
    let url = database().expect("set the disposable test database URL");
    fails_with(
        &[
            ("JWT_SECRET", SECRET),
            ("DB_TABLE_PREFIX", "startup_missing_"),
            ("DATABASE_URL", &url),
        ],
        &["--issue-simulator-token", "999999"],
        "The service account must be active and have only tracking.positions.send",
    );
}

#[test]
#[ignore = "requires a disposable MariaDB database named amason_auth_test"]
fn it_stops_on_every_invalid_optional_setting() {
    let url = database().expect("set the disposable test database URL");
    let base = [
        ("JWT_SECRET", SECRET),
        ("DB_TABLE_PREFIX", "startup_missing_"),
        ("DATABASE_URL", url.as_str()),
        ("API_BIND_ADDR", "127.0.0.1:0"),
    ];
    let with = |extra: &[(&'static str, &'static str)]| {
        let mut vars = base.to_vec();
        vars.extend_from_slice(extra);
        vars
    };

    fails_with(
        &with(&[("API_BIND_ADDR", "not an address")]),
        &[],
        "could not listen on not an address",
    );
    // Redsys variables only work all together.
    fails_with(
        &with(&[("REDSYS_MERCHANT_CODE", "999123456")]),
        &[],
        "Set all Redsys variables together",
    );
    fails_with(
        &with(&[("DOCUMENT_STORAGE_BACKEND", "s3")]),
        &[],
        "DOCUMENT_STORAGE_BACKEND must be local or ftp",
    );
    fails_with(
        &with(&[("NATS_URL", "nats://127.0.0.1:1")]),
        &[],
        "NATS_ENV must be dev or prod when NATS_URL is set",
    );
    fails_with(
        &with(&[("NATS_URL", "nats://127.0.0.1:1"), ("NATS_ENV", "prod")]),
        &[],
        "JetStream production requires the production database tables",
    );
}
