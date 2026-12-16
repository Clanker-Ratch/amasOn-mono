use api::{
    AppState,
    auth::{RequirePermission, RoutePermission},
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::get,
};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

struct ReadInvoices;

impl RoutePermission for ReadInvoices {
    const CODE: &'static str = "invoices.read";
}

fn router(state: &AppState) -> Router {
    Router::new()
        .route(
            "/documents/invoices",
            get(|_: RequirePermission<ReadInvoices>| async { StatusCode::NO_CONTENT }),
        )
        .with_state(state.clone())
}

async fn request(app: &Router, token: Option<&str>) -> axum::response::Response {
    let mut request =
        Request::get("/documents/invoices").header("X-User-Email", "accounting@amason.test");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    app.clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn rejected_tokens_do_not_consult_the_database() {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool);
    let app = router(&state);
    assert_eq!(request(&app, None).await.status(), StatusCode::UNAUTHORIZED);
    for purpose in [Purpose::Refresh, Purpose::Simulator] {
        let token = state.jwt.issue(1, purpose).unwrap();
        assert_eq!(
            request(&app, Some(&token)).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_permissions_test"]
async fn sales_cannot_open_accounting_invoices_but_the_administrator_can() {
    let url = std::env::var("PERMISSIONS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_permissions_test");

    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, active BOOLEAN NOT NULL,
           type VARCHAR(20) NOT NULL, department_id INT);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_app_user VALUES (1, 1, 'employee', 10), (2, 1, 'employee', 20),
           (3, 0, 'employee', 20), (4, 1, 'employee', 20), (5, 1, 'admin', NULL), (6, 0, 'admin', NULL);
         INSERT INTO dev_role VALUES (1, 20), (2, NULL);
         INSERT INTO dev_permission VALUES (1, 'invoices.read', 20);
         INSERT INTO dev_role_permission VALUES (1, 1), (2, 1);
         INSERT INTO dev_user_role VALUES (1, 1), (1, 2), (2, 1), (3, 1);",
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool);
    let app = router(&state);
    for (id, expected) in [
        (1, StatusCode::FORBIDDEN),
        (2, StatusCode::NO_CONTENT),
        (3, StatusCode::UNAUTHORIZED),
        (4, StatusCode::FORBIDDEN),
        // An active administrator passes every check without any role.
        (5, StatusCode::NO_CONTENT),
        (6, StatusCode::UNAUTHORIZED),
    ] {
        let token = state.jwt.issue(id, Purpose::Access).unwrap();
        let response = request(&app, Some(&token)).await;
        assert_eq!(response.status(), expected);
        if expected == StatusCode::FORBIDDEN {
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["code"], "PERMISSION_DENIED");
        }
    }
}
