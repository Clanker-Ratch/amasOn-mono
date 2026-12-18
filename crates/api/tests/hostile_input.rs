//! Hostile text in the public store search and product pages: SQL injection,
//! markup, control characters and odd encodings must be treated as plain data
//! (MKT-04). Uses temporary tables on one connection, like `store.rs`.

use api::{AppState, app, jwt::Jwt};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::Value;
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const SCRIPT: &str = "<script>alert(1)</script>";

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn hostile_text_is_data_in_the_public_store() {
    let url =
        std::env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(&format!(
        "CREATE TEMPORARY TABLE dev_collaborator (
           id INT PRIMARY KEY, legal_name VARCHAR(150) NOT NULL, trade_name VARCHAR(150),
           active TINYINT(1) NOT NULL DEFAULT 1);
         CREATE TEMPORARY TABLE dev_sales_agreement (
           id INT PRIMARY KEY, collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,
           accepted_sequence INT, end_date DATE);
         CREATE TEMPORARY TABLE dev_sales_negotiation_step (
           agreement_id INT NOT NULL, sequence INT NOT NULL, start_date DATE NOT NULL,
           PRIMARY KEY (agreement_id, sequence));
         CREATE TEMPORARY TABLE dev_product (
           id INT PRIMARY KEY, collaborator_id INT, reference VARCHAR(40) NOT NULL,
           name VARCHAR(150) NOT NULL, description TEXT, price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00, stock INT, active TINYINT(1) NOT NULL DEFAULT 1);
         CREATE TEMPORARY TABLE dev_setting (
           setting_key VARCHAR(80) PRIMARY KEY, setting_value VARCHAR(500) NOT NULL);
         INSERT INTO dev_collaborator VALUES (1, 'Seller SL', 'Seller', 1), (2, 'Hidden SL', NULL, 1);
         INSERT INTO dev_sales_agreement VALUES (1, 1, 'agreed', 1, NULL), (2, 2, 'suspended', 1, NULL);
         INSERT INTO dev_sales_negotiation_step VALUES
           (1, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY)), (2, 1, DATE_SUB(UTC_DATE(), INTERVAL 30 DAY));
         INSERT INTO dev_product VALUES
           (1, 1, 'ONE-1', 'Taza', 'Hecha a mano', 1000, 21.00, 4, 1),
           (2, 1, 'XSS-1', '{SCRIPT}', 'Click <a href=\"javascript:alert(1)\">here</a>', 500, 21.00, 1, 1),
           (3, 2, 'HID-1', 'Producto oculto', NULL, 900, 21.00, 5, 1);"
    ))
    .execute(&database)
    .await
    .unwrap();
    let api = app(AppState::new(Jwt::new(&[5; 32]).unwrap(), database.clone()));

    // Every one of these is a search text, not SQL: none opens the hidden
    // product, none breaks the query and the tables are still there after.
    for hostile in [
        "' OR '1'='1",
        "' OR 1=1 -- ",
        "'; DROP TABLE dev_product; -- ",
        "\" OR \"\"=\"",
        "') UNION SELECT 1,2,3,4,5,6,7,8 -- ",
        "\\",
        "\\' OR 1=1 -- ",
        "%27%20OR%201%3D1",
        "_",
        "%_%",
        "Taza\u{0}",
        "ｔａｚａ",
        "💥",
        "<img src=x onerror=alert(1)>",
    ] {
        let encoded = encode(hostile);
        let (status, headers, body) =
            get(&api, &format!("/api/v1/store/products?q={encoded}")).await;
        assert!(
            status == StatusCode::OK || status == StatusCode::BAD_REQUEST,
            "{hostile:?} answered {status}"
        );
        assert_json(&headers);
        if status == StatusCode::OK {
            for product in body.as_array().unwrap() {
                assert_ne!(product["id"], 3, "{hostile:?} found the hidden product");
            }
        }
    }
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_product")
        .fetch_one(&database)
        .await
        .unwrap();
    assert_eq!(tables, 3, "a search changed the data");

    // A hostile id is not found, never an error.
    for id in [
        "1%20OR%201=1",
        "1;DROP%20TABLE%20dev_product",
        "%27",
        "1e0",
        "0x1",
        "２",
    ] {
        let (status, headers, _) = get(&api, &format!("/api/v1/store/products/{id}")).await;
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::BAD_REQUEST,
            "{id} answered {status}"
        );
        assert_json(&headers);
    }

    // Markup in a product is returned as text inside JSON, which a browser
    // does not run as a page: the type is JSON, not HTML.
    let (status, headers, product) = get(&api, "/api/v1/store/products/2").await;
    assert_eq!(status, StatusCode::OK);
    assert_json(&headers);
    assert_eq!(product["name"], SCRIPT);
    let raw = product.to_string();
    assert!(
        raw.contains("javascript:alert(1)"),
        "stored as data, unchanged"
    );

    // A very long query string is refused, not passed on.
    let long = "a".repeat(10_000);
    let (status, _, _) = get(&api, &format!("/api/v1/store/products?q={long}")).await;
    assert!(
        status == StatusCode::BAD_REQUEST || status == StatusCode::URI_TOO_LONG,
        "answered {status}"
    );
}

/// Percent-encodes everything but letters and digits.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn assert_json(headers: &axum::http::HeaderMap) {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    assert!(
        kind.starts_with("application/json"),
        "content type {kind:?}"
    );
}

async fn get(api: &Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
    let response = api
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, headers, json)
}
