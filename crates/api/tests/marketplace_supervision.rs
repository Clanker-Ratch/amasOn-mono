//! Administration supervises the marketplace (MKT-03, MKT-06).

use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;

const ADMIN: i32 = 1;
const CLERK: i32 = 2;
const SUPERVISOR: i32 = 3;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn administration_finds_and_withdraws_products_and_sellers() {
    let url =
        std::env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    // One connection that holds temporary tables, so this test can share the
    // CI database with others and leave nothing behind.
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (
           id INT PRIMARY KEY, type VARCHAR(20) NOT NULL, department_id INT, active TINYINT(1) NOT NULL);
         INSERT INTO dev_app_user VALUES (1, 'admin', NULL, 1), (2, 'employee', 10, 1), (3, 'employee', 10, 1);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (5, 10);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT);
         INSERT INTO dev_user_role VALUES (3, 5);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(60), department_id INT);
         INSERT INTO dev_permission VALUES (7, 'marketplace.agreements.manage', 10);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT);
         INSERT INTO dev_role_permission VALUES (5, 7);
         CREATE TEMPORARY TABLE dev_collaborator (
           id INT PRIMARY KEY, tax_id VARCHAR(15) NOT NULL, legal_name VARCHAR(150) NOT NULL,
           trade_name VARCHAR(150));
         INSERT INTO dev_collaborator VALUES
           (20, 'B11111111', 'Óptica Sur S.L.', 'Ópticas Sol'),
           (21, 'B22222222', 'Cerámica Norte S.L.', NULL),
           (22, 'B33333333', 'Sin Acuerdo S.L.', NULL);
         CREATE TEMPORARY TABLE dev_sales_agreement (
           id INT PRIMARY KEY, collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,
           status_reason VARCHAR(255), row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_sales_agreement (id, collaborator_id, status) VALUES
           (30, 20, 'agreed'), (31, 21, 'agreed'), (32, 21, 'terminated'), (33, 22, 'negotiating');
         CREATE TEMPORARY TABLE dev_product (
           id INT PRIMARY KEY, collaborator_id INT, reference VARCHAR(40) NOT NULL, name VARCHAR(150) NOT NULL,
           price_cents INT, stock INT, active TINYINT(1) NOT NULL DEFAULT 1, row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_product (id, collaborator_id, reference, name, price_cents, stock) VALUES
           (40, 20, 'SOL-1', 'Gafas 50% sol', 2500, 4),
           (41, 20, 'SOL-2', 'Funda', 500, NULL),
           (42, 21, 'CER-1', 'Jarrón', 3000, 1),
           (43, NULL, 'OWN-1', 'Caja propia', 100, 10);
         CREATE TEMPORARY TABLE dev_audit_log (
           id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20) NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT,
           occurred_at DATETIME(3) NOT NULL);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());

    // Only who may manage sellers can supervise the marketplace.
    let all = "/api/v1/marketplace/products";
    assert_eq!(
        call(&state, CLERK, Method::GET, all, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, products) = call(&state, SUPERVISOR, Method::GET, all, None).await;
    assert_eq!(status, StatusCode::OK);
    // Own products are not part of the marketplace.
    assert_eq!(ids(&products), [42, 41, 40]);
    assert_eq!(
        products[0]["seller"],
        json!({"id": 21, "name": "Cerámica Norte S.L.", "tax_id": "B22222222", "agreement_status": "agreed"})
    );
    assert_eq!(products[1]["seller"]["name"], "Ópticas Sol");

    // Searchable by seller: by its id, its names or its tax ID.
    for path in [
        "/api/v1/marketplace/products?seller_id=20",
        "/api/v1/marketplace/products?q=optica%20sur",
        "/api/v1/marketplace/products?q=B11111111",
    ] {
        let (_, found) = call(&state, ADMIN, Method::GET, path, None).await;
        assert_eq!(ids(&found), [41, 40], "{path}");
    }
    // `%` is text, not a wildcard.
    let (_, found) = call(
        &state,
        ADMIN,
        Method::GET,
        "/api/v1/marketplace/products?q=50%25",
        None,
    )
    .await;
    assert_eq!(ids(&found), [40]);
    for path in [
        "/api/v1/marketplace/products?seller_id=0",
        "/api/v1/marketplace/products?color=red",
    ] {
        assert_eq!(
            call(&state, ADMIN, Method::GET, path, None).await.0,
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }

    // Withdraw one product.
    let withdraw = "/api/v1/marketplace/products/42/withdraw";
    assert_eq!(
        call(&state, CLERK, Method::POST, withdraw, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, product) = call(
        &state,
        SUPERVISOR,
        Method::POST,
        withdraw,
        Some(json!({"reason": "  Imitación  "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(product["active"], false);
    assert_eq!(
        call(&state, ADMIN, Method::POST, withdraw, None).await.0,
        StatusCode::CONFLICT
    );
    for path in [
        "/api/v1/marketplace/products/43/withdraw",
        "/api/v1/marketplace/products/99/withdraw",
    ] {
        assert_eq!(
            call(&state, ADMIN, Method::POST, path, None).await.0,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let (_, active) = call(
        &state,
        ADMIN,
        Method::GET,
        "/api/v1/marketplace/products?active=true",
        None,
    )
    .await;
    assert_eq!(ids(&active), [41, 40]);

    // Withdraw a seller's permission: its agreement is suspended and its
    // products leave the marketplace.
    let (status, result) = call(
        &state,
        ADMIN,
        Method::POST,
        "/api/v1/marketplace/sellers/20/withdraw",
        Some(json!({"reason": "Incumple el acuerdo"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        result,
        json!({"seller_id": 20, "agreement_id": 30, "agreement_status": "suspended", "withdrawn_product_ids": [40, 41]})
    );
    let agreement: (String, Option<String>) = sqlx::query_as(
        "SELECT CAST(status AS CHAR), status_reason FROM dev_sales_agreement WHERE id = 30",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        agreement,
        ("suspended".into(), Some("Incumple el acuerdo".into()))
    );
    let (_, products) = call(
        &state,
        ADMIN,
        Method::GET,
        "/api/v1/marketplace/products?seller_id=20",
        None,
    )
    .await;
    assert!(
        products
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["active"] == false)
    );
    assert_eq!(products[0]["seller"]["agreement_status"], "suspended");

    // No agreement in force: nothing to withdraw.
    let reason = json!({"reason": "Revisión"});
    for seller in [20, 22] {
        assert_eq!(
            call(
                &state,
                ADMIN,
                Method::POST,
                &format!("/api/v1/marketplace/sellers/{seller}/withdraw"),
                Some(reason.clone())
            )
            .await
            .0,
            StatusCode::CONFLICT,
            "{seller}"
        );
    }
    assert_eq!(
        call(
            &state,
            ADMIN,
            Method::POST,
            "/api/v1/marketplace/sellers/99/withdraw",
            Some(reason)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    for missing in [None, Some(json!({"reason": "   "}))] {
        assert_eq!(
            call(
                &state,
                ADMIN,
                Method::POST,
                "/api/v1/marketplace/sellers/21/withdraw",
                missing
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }
    let long = json!({"reason": "x".repeat(256)});
    assert_eq!(
        call(
            &state,
            ADMIN,
            Method::POST,
            "/api/v1/marketplace/sellers/21/withdraw",
            Some(long)
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Every withdrawal is audited, with who did it.
    assert_eq!(
        audit(&pool).await,
        [
            (
                SUPERVISOR,
                "product".into(),
                42,
                r#"{"active":false,"reason":"Imitación"}"#.into()
            ),
            (
                ADMIN,
                "sales_agreement".into(),
                30,
                r#"{"status":"suspended","status_reason":"Incumple el acuerdo"}"#.into()
            ),
            (
                ADMIN,
                "product".into(),
                40,
                r#"{"active":false,"reason":"Incumple el acuerdo","sales_agreement_id":30}"#.into()
            ),
            (
                ADMIN,
                "product".into(),
                41,
                r#"{"active":false,"reason":"Incumple el acuerdo","sales_agreement_id":30}"#.into()
            ),
        ]
    );
}

fn ids(products: &Value) -> Vec<i64> {
    products
        .as_array()
        .unwrap()
        .iter()
        .map(|product| product["id"].as_i64().unwrap())
        .collect()
}

async fn audit(pool: &MySqlPool) -> Vec<(i32, String, i64, String)> {
    sqlx::query_as(
        "SELECT user_id, entity, entity_id, data_after FROM dev_audit_log
         WHERE action = 'update' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn call(
    state: &AppState,
    caller: i32,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let token = state.jwt.issue(caller, Purpose::Access).unwrap();
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    let body = if let Some(body) = body {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let response = app(state.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}
