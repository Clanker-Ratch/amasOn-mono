//! The superadmin's activity log (AUD-03): who may read it, what it records
//! and who is never recorded.

use api::{
    AppState,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

async fn call(
    app: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let token = state.jwt.issue(user, Purpose::Access).unwrap();
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, bytes.to_vec())
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn only_the_superadmin_reads_the_log_and_customers_are_never_in_it() {
    let url =
        std::env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    // One connection that holds temporary tables, so this test can share the
    // CI database with others and leave nothing behind.
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (
           id INT PRIMARY KEY, email VARCHAR(150) NOT NULL, type VARCHAR(20) NOT NULL,
           active TINYINT(1) NOT NULL, department_id INT NULL, is_department_head TINYINT(1) NOT NULL DEFAULT 0);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT NULL);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT NULL);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT);
         CREATE TEMPORARY TABLE dev_activity_log (
           id BIGINT AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL,
           kind ENUM('started', 'abandoned', 'failed') NOT NULL, block VARCHAR(50) NOT NULL,
           process VARCHAR(100) NOT NULL, detail VARCHAR(255) NULL, occurred_at DATETIME(3) NOT NULL);
         INSERT INTO dev_app_user (id, email, type, active) VALUES
           (1, 'sales@amason.com', 'employee', 1),
           (2, 'super@amason.com', 'employee', 1),
           (3, 'admin@amason.com', 'admin', 1),
           (4, 'buyer@customer.test', 'customer', 1);
         INSERT INTO dev_role VALUES (1, NULL);
         INSERT INTO dev_permission VALUES (1, 'superadmin.log', NULL);
         INSERT INTO dev_role_permission VALUES (1, 1);
         INSERT INTO dev_user_role VALUES (2, 1);",
    )
    .execute(&database)
    .await
    .unwrap();

    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), database.clone());
    let app = api::app(state.clone());
    let log = "/api/v1/superadmin/activity-log";

    // Employees report what they start and abandon.
    for body in [
        r#"{"kind":"started","block":"shipments","process":"Register shipment"}"#,
        r#"{"kind":"abandoned","block":"shipments","process":"Register shipment"}"#,
        r#"{"kind":"started","block":"mail","process":"Write message"}"#,
    ] {
        let (status, _) = call(
            &app,
            &state,
            1,
            "POST",
            "/api/v1/activity-log/events",
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    // A malformed event is refused, and so is a customer.
    let (status, _) = call(
        &app,
        &state,
        1,
        "POST",
        "/api/v1/activity-log/events",
        Some(r#"{"kind":"started","block":"Bad Block","process":"x"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &app,
        &state,
        4,
        "POST",
        "/api/v1/activity-log/events",
        Some(r#"{"kind":"started","block":"mail","process":"Write message"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let customer_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_activity_log WHERE user_id = 4")
            .fetch_one(&database)
            .await
            .unwrap();
    assert_eq!(customer_rows, 0);

    // A server error becomes a failed procedure of whoever made the request
    // (the audit_log table does not exist yet, so this route fails).
    let (status, _) = call(&app, &state, 3, "GET", "/api/v1/audit-log", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    // Only a role that grants the permission reads the log: neither an
    // ordinary employee nor the administrator does.
    for user in [1, 3] {
        let (status, _) = call(&app, &state, user, "GET", log, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "user {user}");
    }
    let (status, bytes) = call(&app, &state, 2, "GET", log, None).await;
    assert_eq!(status, StatusCode::OK);
    let all: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(all.as_array().unwrap().len(), 4);
    assert_eq!(all[0]["kind"], "failed");
    assert_eq!(all[0]["user_email"], "admin@amason.com");
    assert_eq!(all[0]["block"], "audit-log");

    // Filters by person, block and kind.
    let (_, bytes) = call(
        &app,
        &state,
        2,
        "GET",
        &format!("{log}?user=1&block=shipments&kind=abandoned"),
        None,
    )
    .await;
    let filtered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(filtered.as_array().unwrap().len(), 1);
    let (_, bytes) = call(
        &app,
        &state,
        2,
        "GET",
        &format!("{log}?before=2000-01-01T00:00:00%2B01:00"),
        None,
    )
    .await;
    let none: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(none.as_array().unwrap().is_empty());

    // The PDF export is for the superadmin too, and is itself audited.
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_audit_log (
           id BIGINT AUTO_INCREMENT PRIMARY KEY, user_id INT NULL, action VARCHAR(20) NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT NULL, data_before LONGTEXT NULL,
           data_after LONGTEXT NULL, occurred_at DATETIME(3) NOT NULL)",
    )
    .execute(&database)
    .await
    .unwrap();
    let export = format!("{log}/export");
    let (status, _) = call(&app, &state, 3, "GET", &export, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, bytes) = call(&app, &state, 2, "GET", &export, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(b"%PDF-"));
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity = 'activity_log' AND action = 'download'",
    )
    .fetch_one(&database)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}
