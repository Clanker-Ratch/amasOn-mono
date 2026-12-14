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

    sqlx::query(
        "CREATE TABLE DEV_app_user (
            id INT PRIMARY KEY, email VARCHAR(150) UNIQUE NOT NULL, password_hash VARCHAR(255) NOT NULL,
            type ENUM('admin','employee','collaborator','customer','service') NOT NULL,
            active TINYINT(1) NOT NULL, failed_attempts TINYINT NOT NULL DEFAULT 0,
            locked_until DATETIME NULL, updated_at DATETIME NOT NULL
        )",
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
    sqlx::query(
        "INSERT INTO DEV_app_user (id, email, password_hash, type, active, updated_at)
         VALUES (1, ?, ?, 'employee', 1, UTC_TIMESTAMP())",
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
        "UPDATE DEV_app_user SET locked_until = UTC_TIMESTAMP() - INTERVAL 1 SECOND WHERE id = 1",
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
    let failures: i8 = sqlx::query_scalar("SELECT failed_attempts FROM DEV_app_user WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(failures, 0);

    let state = AppState::new(Jwt::new(TEST_JWT_SECRET.as_bytes()).unwrap(), pool);
    check_login_and_refresh(&state, email).await;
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
    let mobile = request(state, "login", Some(body.clone()), None).await;
    assert_eq!(mobile.status(), StatusCode::OK);
    let tokens = json_body(mobile).await;
    assert_eq!(tokens["expires_in"], 900);
    let access = tokens["access_token"].as_str().unwrap();
    let refresh_token = tokens["refresh_token"].as_str().unwrap();
    assert!(matches!(
        state.jwt.verify(access).unwrap().purpose,
        Purpose::Access
    ));
    assert!(matches!(
        state.jwt.verify(refresh_token).unwrap().purpose,
        Purpose::Refresh
    ));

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
    assert!(json_body(refreshed).await["access_token"].is_string());

    let mut web_body = body;
    web_body["client"] = json!("web");
    let web = request(state, "login", Some(web_body), None).await;
    assert_eq!(web.status(), StatusCode::OK);
    let cookie = web.headers()[header::SET_COOKIE].to_str().unwrap();
    for attribute in ["HttpOnly", "Secure", "SameSite=Strict", "Max-Age=28800"] {
        assert!(cookie.contains(attribute));
    }
    let cookie = cookie.split(';').next().unwrap().to_owned();
    assert!(json_body(web).await.get("refresh_token").is_none());
    assert_eq!(
        request(state, "refresh", None, Some(&cookie))
            .await
            .status(),
        StatusCode::OK
    );

    sqlx::query("UPDATE DEV_app_user SET active = 0 WHERE id = 1")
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
        "INSERT INTO DEV_app_user VALUES (2, 'simulator@amason.test', 'disabled', 'service', 1, 0, NULL, UTC_TIMESTAMP());
         CREATE TABLE DEV_user_role (user_id INT, role_id INT);
         CREATE TABLE DEV_permission (id INT, code VARCHAR(80));
         CREATE TABLE DEV_role_permission (role_id INT, permission_id INT);
         INSERT INTO DEV_user_role VALUES (2, 1);
         INSERT INTO DEV_permission VALUES (1, 'tracking.positions.send'), (2, 'tracking.extra');
         INSERT INTO DEV_role_permission VALUES (1, 1);",
    )
    .execute(&state.database)
    .await
    .unwrap();
    assert!(active_simulator(&state.database, 2).await.unwrap());
    sqlx::query("INSERT INTO DEV_role_permission VALUES (1, 2)")
        .execute(&state.database)
        .await
        .unwrap();
    assert!(!active_simulator(&state.database, 2).await.unwrap());
    sqlx::query("DELETE FROM DEV_role_permission WHERE permission_id = 2")
        .execute(&state.database)
        .await
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(axum::serve(listener, app(state.clone())).into_future());
    let issued = Command::new(env!("CARGO_BIN_EXE_api"))
        .current_dir(env::temp_dir())
        .env("DATABASE_URL", env::var("AUTH_TEST_DATABASE_URL").unwrap())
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

    sqlx::query("UPDATE DEV_app_user SET active = 0 WHERE id = 2")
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
