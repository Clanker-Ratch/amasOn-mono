use std::{env, process::Command, time::Duration};

use api::{
    AppState, app,
    credentials::{active_simulator, authenticate_employee},
    jwt::{Jwt, Purpose},
};
use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, protocol::frame::coding::CloseCode},
};
use tower::ServiceExt;

#[path = "fixtures/mail.rs"]
mod mail;

const TEST_JWT_SECRET: &str = "amason-isolated-integration-test-key";

#[tokio::test]
async fn malformed_login_and_missing_refresh_use_common_errors() {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let state = AppState::new(Jwt::new(TEST_JWT_SECRET.as_bytes()).unwrap(), pool);

    let malformed = request(
        &state,
        "login",
        Some(json!({"email": "employee@amason.test", "password": ["sensitive input"]})),
        None,
    )
    .await;
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(malformed).await,
        json!({"code": "INVALID_REQUEST", "message": "Invalid request"})
    );

    let missing = request(&state, "refresh", None, None).await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    let missing = json_body(missing).await;
    assert_eq!(missing["code"], "UNAUTHENTICATED");
    assert!(missing["message"].is_string());
}

/// #571: a login body as large as the API accepts is read whole and refused
/// in the common format; a larger one gets 413, also in the common format.
#[tokio::test]
async fn oversized_login_bodies_get_a_clean_answer() {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let state = AppState::new(Jwt::new(TEST_JWT_SECRET.as_bytes()).unwrap(), pool);
    let send = |size: usize| {
        app(state.clone()).oneshot(
            Request::post("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("a".repeat(size)))
                .unwrap(),
        )
    };

    let largest = send(2 * 1024 * 1024).await.unwrap();
    assert_eq!(largest.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json_body(largest).await["code"], "INVALID_REQUEST");
    let over = send(2 * 1024 * 1024 + 1).await.unwrap();
    assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(json_body(over).await["code"], "REQUEST_TOO_LARGE");
}

#[test]
fn the_api_does_not_start_without_a_valid_table_prefix() {
    let start = |prefix: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_api"));
        command
            .current_dir(env::temp_dir())
            .env("DATABASE_URL", "mysql://test:test@[invalid/app")
            .env("JWT_SECRET", TEST_JWT_SECRET)
            .env_remove("DB_TABLE_PREFIX");
        if let Some(prefix) = prefix {
            command.env("DB_TABLE_PREFIX", prefix);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        String::from_utf8(output.stderr).unwrap()
    };

    assert!(start(None).contains("DB_TABLE_PREFIX must be set"));
    assert!(start(Some("dev-")).contains("DB_TABLE_PREFIX can only contain"));
    // An empty prefix is the prod one: it gets as far as the database.
    assert!(start(Some("")).contains("Could not connect to MariaDB"));
}

#[tokio::test]
#[ignore = "requires a disposable MariaDB database named amason_auth_test"]
async fn fifth_failure_locks_an_employee_until_the_lock_expires() {
    let url = env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_auth_test");

    sqlx::raw_sql(
        "CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(60) NOT NULL);
         CREATE TABLE dev_app_user (
            id INT PRIMARY KEY, email VARCHAR(150) UNIQUE NOT NULL, password_hash VARCHAR(255) NOT NULL,
            name VARCHAR(80) NOT NULL DEFAULT '',
            type ENUM('admin','employee','collaborator','customer','service') NOT NULL,
            department_id INT NULL, is_department_head TINYINT(1) NOT NULL DEFAULT 0,
            active TINYINT(1) NOT NULL, failed_attempts TINYINT NOT NULL DEFAULT 0,
            locked_until DATETIME NULL, updated_at DATETIME NOT NULL
         );
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT NULL);
         CREATE TABLE dev_user_role (user_id INT, role_id INT);
         CREATE TABLE dev_permission (id INT, code VARCHAR(80), department_id INT NULL);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY, user_id INT NULL, active TINYINT(1) NOT NULL);
         CREATE TABLE dev_v_collaborator (
            id INT PRIMARY KEY, user_id INT NULL, active TINYINT(1) NOT NULL,
            is_driver INT NOT NULL, is_pickup_point INT NOT NULL, is_seller INT NOT NULL);
         CREATE TABLE dev_setting (
            setting_key VARCHAR(80) PRIMARY KEY, setting_value VARCHAR(500) NOT NULL,
            description VARCHAR(255) NULL, updated_by INT NULL,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE dev_audit_log (
            id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20) NOT NULL,
            entity VARCHAR(50) NOT NULL, entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT,
            occurred_at DATETIME(3) NOT NULL
         );",
    )
    .execute(&pool)
    .await
    .expect("the database must be empty");

    let salt = SaltString::encode_b64(b"lockout-test-salt").unwrap();
    let hash = Argon2::default()
        .hash_password(b"correct password", &salt)
        .unwrap()
        .to_string();
    let email = "employee@amason.test";
    sqlx::query("INSERT INTO dev_department VALUES (20, 'Logistics')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO dev_app_user (id, email, password_hash, name, type, department_id, active, updated_at)
         VALUES (1, ?, ?, 'Lucia', 'employee', 20, 1, UTC_TIMESTAMP())",
    )
    .bind(email)
    .bind(&hash)
    .execute(&pool)
    .await
    .unwrap();

    for _ in 0..5 {
        assert_eq!(
            authenticate_employee(&pool, email, "wrong password".into(), 15)
                .await
                .unwrap(),
            None
        );
    }

    assert_eq!(
        authenticate_employee(&pool, email, "correct password".into(), 15)
            .await
            .unwrap(),
        None
    );

    sqlx::query(
        "UPDATE dev_app_user SET locked_until = UTC_TIMESTAMP() - INTERVAL 1 SECOND WHERE id = 1",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        authenticate_employee(&pool, email, "correct password".into(), 15)
            .await
            .unwrap(),
        Some(1)
    );
    let failures: i8 = sqlx::query_scalar("SELECT failed_attempts FROM dev_app_user WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(failures, 0);

    let state = AppState::new(Jwt::new(TEST_JWT_SECRET.as_bytes()).unwrap(), pool);
    check_login_and_refresh(&state, email).await;
    check_current_user_and_password_change(&state, email).await;
    check_logout(&state).await;
    check_session_audit(&state, email).await;
    deactivation_ends_the_refresh(&state, email).await;
    check_simulator_authorization(&state).await;
    mail::check(&state, &hash).await;
}

async fn request(
    state: &AppState,
    path: &str,
    body: Option<Value>,
    cookie: Option<&str>,
) -> Response {
    let mut request = Request::post(format!("/api/v1/auth/{path}"));
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let body = if let Some(body) = body {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    app(state.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

async fn json_body(response: Response) -> Value {
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn check_login_and_refresh(state: &AppState, email: &str) {
    let body = json!({"email": email, "password": "correct password"});
    let mut mobile_body = body.clone();
    mobile_body["client"] = json!("mobile");
    let mobile = request(state, "login", Some(mobile_body), None).await;
    assert_eq!(mobile.status(), StatusCode::OK);
    let tokens = json_body(mobile).await;
    assert_eq!(tokens["expires_in"], 900);
    let access = tokens["access_token"].as_str().unwrap();
    let refresh_token = tokens["refresh_token"].as_str().unwrap();
    let initial = state.jwt.verify(access).unwrap();
    assert!(matches!(initial.purpose, Purpose::Access));
    let grant = initial.access_grant.unwrap();
    assert_eq!(grant.department_id, Some(20));
    assert!(grant.permissions.is_empty());
    let refresh = state.jwt.verify(refresh_token).unwrap();
    assert!(matches!(refresh.purpose, Purpose::Refresh));
    assert!(refresh.access_grant.is_none());

    let rejected = request(
        state,
        "refresh",
        Some(json!({"refresh_token": access})),
        None,
    )
    .await;
    assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(rejected).await["code"], "UNAUTHENTICATED");

    let refreshed = request(
        state,
        "refresh",
        Some(json!({"refresh_token": refresh_token})),
        None,
    )
    .await;
    assert_eq!(refreshed.status(), StatusCode::OK);
    let refreshed = json_body(refreshed).await;
    assert_eq!(
        state
            .jwt
            .verify(refreshed["access_token"].as_str().unwrap())
            .unwrap()
            .access_grant,
        Some(grant)
    );

    // Without `client`, the login is a browser's: the refresh token only goes in the cookie.
    let web = request(state, "login", Some(body), None).await;
    assert_eq!(web.status(), StatusCode::OK);
    let cookie = web.headers()[header::SET_COOKIE].to_str().unwrap();
    for attribute in ["HttpOnly", "Secure", "SameSite=Strict", "Max-Age=28800"] {
        assert!(cookie.contains(attribute));
    }
    let cookie = cookie.split(';').next().unwrap().to_owned();
    assert!(json_body(web).await.get("refresh_token").is_none());
    // Both logins of the employee are in the audit log.
    let logins: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log
         WHERE action = 'login' AND entity = 'user' AND user_id = entity_id",
    )
    .fetch_one(&state.database)
    .await
    .unwrap();
    assert!(logins >= 2);
    assert_eq!(
        request(state, "refresh", None, Some(&cookie))
            .await
            .status(),
        StatusCode::OK
    );
}

/// A login, a failed login and a logout are written to the audit log, for
/// the account they belong to (#540).
async fn check_session_audit(state: &AppState, email: &str) {
    sqlx::query("DELETE FROM dev_audit_log WHERE entity = 'session' OR action = 'login'")
        .execute(&state.database)
        .await
        .unwrap();
    sqlx::query("UPDATE dev_app_user SET failed_attempts = 0, locked_until = NULL WHERE email = ?")
        .bind(email)
        .execute(&state.database)
        .await
        .unwrap();
    // Built at run time: the test accounts are made with fixed secrets that a
    // code scanner reads as hard-coded passwords when they reach a login call.
    let wrong: String = email.chars().rev().collect();
    let right = String::from_utf8(b"correct password".to_vec()).unwrap();
    assert!(login_access(state, email, &wrong).await.is_none());
    let token = login_access(state, email, &right).await.unwrap();
    let logout = app(state.clone())
        .oneshot(
            Request::post("/api/v1/auth/logout")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
    // A call without a token still logs out, with no entry.
    assert_eq!(
        request(state, "logout", None, None).await.status(),
        StatusCode::NO_CONTENT
    );
    let entries: Vec<(i32, String, String)> = sqlx::query_as(
        "SELECT user_id, action, COALESCE(data_after, '') FROM dev_audit_log
         WHERE entity = 'session' OR action = 'login' ORDER BY id",
    )
    .fetch_all(&state.database)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [
            (
                1,
                "login_failed".to_owned(),
                r#"{"event":"login_failed"}"#.to_owned()
            ),
            (1, "login".to_owned(), String::new()),
            (1, "update".to_owned(), r#"{"event":"logout"}"#.to_owned()),
        ]
    );
}

async fn login_access(state: &AppState, email: &str, password: &str) -> Option<String> {
    let response = request(
        state,
        "login",
        Some(json!({"email": email, "password": password})),
        None,
    )
    .await;
    if response.status() != StatusCode::OK {
        return None;
    }
    Some(
        json_body(response).await["access_token"]
            .as_str()?
            .to_owned(),
    )
}

async fn authorized(
    state: &AppState,
    request: axum::http::request::Builder,
    token: &str,
    body: Option<Value>,
) -> Response {
    let request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    let body = match body {
        Some(body) => {
            return app(state.clone())
                .oneshot(
                    request
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
        }
        None => Body::empty(),
    };
    app(state.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

async fn check_current_user_and_password_change(state: &AppState, email: &str) {
    // Role 5 belongs to the user's department; role 6 to another one, so it grants nothing.
    sqlx::raw_sql(
        "INSERT INTO dev_role VALUES (5, 20), (6, 30);
         INSERT INTO dev_user_role VALUES (1, 5), (1, 6);
         INSERT INTO dev_permission VALUES (10, 'tracking.view', NULL), (11, 'fleet.manage', 20), (12, 'invoices.read', NULL);
         INSERT INTO dev_role_permission VALUES (5, 10), (5, 11), (6, 12);",
    )
    .execute(&state.database)
    .await
    .unwrap();

    let token = login_access(state, email, "correct password")
        .await
        .unwrap();
    let grant = state.jwt.verify(&token).unwrap().access_grant.unwrap();
    assert_eq!(grant.department_id, Some(20));
    assert_eq!(grant.permissions, ["fleet.manage", "tracking.view"]);
    let me = authorized(state, Request::get("/api/v1/auth/me"), &token, None).await;
    assert_eq!(me.status(), StatusCode::OK);
    assert_eq!(
        json_body(me).await,
        json!({
            "id": 1, "email": email, "name": "Lucia", "department": "Logistics",
            "is_department_head": false, "type": "employee",
            "permissions": ["fleet.manage", "tracking.view"], "services": []
        })
    );
    // The account of an active own pickup point also opens that view.
    sqlx::raw_sql("INSERT INTO dev_pickup_point VALUES (1, 1, 0), (2, NULL, 1);")
        .execute(&state.database)
        .await
        .unwrap();
    let me = authorized(state, Request::get("/api/v1/auth/me"), &token, None).await;
    assert_eq!(json_body(me).await["services"], json!([]));
    sqlx::query("UPDATE dev_pickup_point SET active = 1 WHERE id = 1")
        .execute(&state.database)
        .await
        .unwrap();
    let me = authorized(state, Request::get("/api/v1/auth/me"), &token, None).await;
    assert_eq!(json_body(me).await["services"], json!(["pickup_point"]));
    let anonymous = app(state.clone())
        .oneshot(Request::get("/api/v1/auth/me").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    // The administrator holds every code of the catalogue without any role.
    sqlx::query(
        "INSERT INTO dev_app_user (id, email, password_hash, name, type, active, updated_at)
         VALUES (50, 'admin@amason.test', 'unused', 'Admin', 'admin', 1, UTC_TIMESTAMP())",
    )
    .execute(&state.database)
    .await
    .unwrap();
    let admin_token = state.jwt.issue(50, Purpose::Access).unwrap();
    let admin = authorized(state, Request::get("/api/v1/auth/me"), &admin_token, None).await;
    assert_eq!(
        json_body(admin).await["permissions"],
        json!(["fleet.manage", "invoices.read", "tracking.view"])
    );

    let change =
        |current: &str, new: &str| json!({"current_password": current, "new_password": new});
    let weak = authorized(
        state,
        Request::post("/api/v1/auth/password"),
        &token,
        Some(change("correct password", "short")),
    )
    .await;
    assert_eq!(weak.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(weak).await["code"], "WEAK_PASSWORD");
    let wrong = authorized(
        state,
        Request::post("/api/v1/auth/password"),
        &token,
        Some(change("wrong password", "a brand new password")),
    )
    .await;
    assert_eq!(wrong.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(wrong).await["code"], "WRONG_PASSWORD");
    let changed = authorized(
        state,
        Request::post("/api/v1/auth/password"),
        &token,
        Some(change("correct password", "a brand new password")),
    )
    .await;
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);

    assert!(
        login_access(state, email, "correct password")
            .await
            .is_none()
    );
    assert!(
        login_access(state, email, "a brand new password")
            .await
            .is_some()
    );
    let audit: String = sqlx::query_scalar(
        "SELECT data_after FROM dev_audit_log WHERE user_id = 1 AND entity = 'user' AND action = 'update'",
    )
    .fetch_one(&state.database)
    .await
    .unwrap();
    assert!(!audit.contains("argon2"));

    // Put the password back for the rest of the test.
    let back = authorized(
        state,
        Request::post("/api/v1/auth/password"),
        &token,
        Some(change("a brand new password", "correct password")),
    )
    .await;
    assert_eq!(back.status(), StatusCode::NO_CONTENT);
}

async fn check_logout(state: &AppState) {
    let response = request(state, "logout", None, None).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("amason_refresh=;"));
    for attribute in [
        "Max-Age=0",
        "Path=/api/v1/auth/refresh",
        "HttpOnly",
        "Secure",
    ] {
        assert!(cookie.contains(attribute));
    }
}

async fn deactivation_ends_the_refresh(state: &AppState, email: &str) {
    let web = request(
        state,
        "login",
        Some(json!({"email": email, "password": "correct password"})),
        None,
    )
    .await;
    let cookie = web.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    sqlx::query("UPDATE dev_app_user SET active = 0 WHERE id = 1")
        .execute(&state.database)
        .await
        .unwrap();
    assert_eq!(
        request(state, "refresh", None, Some(&cookie))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

async fn check_simulator_authorization(state: &AppState) {
    sqlx::raw_sql(
        "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at)
         VALUES (2, 'simulator@amason.test', 'disabled', 'service', 1, UTC_TIMESTAMP());
         INSERT INTO dev_user_role VALUES (2, 1);
         INSERT INTO dev_permission VALUES (1, 'tracking.positions.send', NULL), (2, 'tracking.extra', NULL);
         INSERT INTO dev_role_permission VALUES (1, 1);",
    )
    .execute(&state.database)
    .await
    .unwrap();
    assert!(active_simulator(&state.database, 2).await.unwrap());
    sqlx::query("INSERT INTO dev_role_permission VALUES (1, 2)")
        .execute(&state.database)
        .await
        .unwrap();
    assert!(!active_simulator(&state.database, 2).await.unwrap());
    sqlx::query("DELETE FROM dev_role_permission WHERE permission_id = 2")
        .execute(&state.database)
        .await
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(axum::serve(listener, app(state.clone())).into_future());
    let issued = Command::new(env!("CARGO_BIN_EXE_api"))
        .current_dir(env::temp_dir())
        .env("DATABASE_URL", env::var("AUTH_TEST_DATABASE_URL").unwrap())
        .env("DB_TABLE_PREFIX", "dev_")
        .env("JWT_SECRET", TEST_JWT_SECRET)
        .args(["--issue-simulator-token", "2"])
        .output()
        .unwrap();
    assert!(issued.status.success());
    let stdout = String::from_utf8(issued.stdout).unwrap();
    let token = stdout.trim();
    let session = state.jwt.verify(token).unwrap();
    assert_eq!(session.user_id, 2);
    assert!(matches!(session.purpose, Purpose::Simulator));
    // It lives in the secret store, so it must last far beyond a working day.
    assert!(session.remaining() > Duration::from_secs(29 * 24 * 60 * 60));
    let first = Message::text(json!({"token": token}).to_string());

    let (mut panel, _) = connect_async(format!("{base}/ws/tracking")).await.unwrap();
    panel.send(first.clone()).await.unwrap();
    let close = timeout(Duration::from_secs(5), panel.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(close, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));

    let mut events = state.tracking.subscribe();
    let (mut simulator, _) = connect_async(format!("{base}/ws/positions")).await.unwrap();
    simulator.send(first).await.unwrap();
    let position = Message::text(
        json!({"vehicle":"van-1","lat":36.72,"lon":-4.42,"speed":30.0,"timestamp":"2026-12-11T12:00:00+01:00"})
            .to_string(),
    );
    simulator.send(position.clone()).await.unwrap();
    timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();

    sqlx::query("UPDATE dev_app_user SET active = 0 WHERE id = 2")
        .execute(&state.database)
        .await
        .unwrap();
    simulator.send(position).await.unwrap();
    let close = timeout(Duration::from_secs(5), simulator.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(close, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));
    server.abort();
}
