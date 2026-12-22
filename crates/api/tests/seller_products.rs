//! A seller lists, publishes and edits its own products (MKT-03).

use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const EMPLOYEE: i32 = 1;
/// A customer whose collaborator has an agreement in force.
const SELLER: i32 = 7;
/// A collaborator whose agreement is suspended.
const SUSPENDED: i32 = 8;
/// A customer that is not a collaborator.
const CUSTOMER: i32 = 9;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn a_seller_manages_only_its_own_products() {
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
         INSERT INTO dev_app_user VALUES (1, 'employee', 10, 1), (7, 'customer', NULL, 1),
           (8, 'customer', NULL, 1), (9, 'customer', NULL, 1);
         CREATE TEMPORARY TABLE dev_collaborator (
           id INT PRIMARY KEY, user_id INT, active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_collaborator (id, user_id) VALUES (20, 7), (21, 8);
         CREATE TEMPORARY TABLE dev_sales_agreement (
           id INT PRIMARY KEY, collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,
           accepted_sequence INT, end_date DATE);
         INSERT INTO dev_sales_agreement VALUES (30, 20, 'agreed', 1, NULL), (31, 21, 'suspended', 1, NULL);
         CREATE TEMPORARY TABLE dev_sales_negotiation_step (
           agreement_id INT, sequence INT, start_date DATE NOT NULL);
         INSERT INTO dev_sales_negotiation_step VALUES (30, 1, '2026-01-01'), (31, 1, '2026-01-01');
         CREATE TEMPORARY TABLE dev_product (
           id INT PRIMARY KEY AUTO_INCREMENT, supplier_id INT, collaborator_id INT,
           reference VARCHAR(40) NOT NULL UNIQUE, name VARCHAR(150) NOT NULL, description TEXT,
           is_own TINYINT(1) NOT NULL DEFAULT 0, price_cents INT, vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00,
           weight_g INT, length_cm SMALLINT, width_cm SMALLINT, height_cm SMALLINT,
           stock INT, min_stock INT, active TINYINT(1) NOT NULL DEFAULT 1,
           row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_product (id, collaborator_id, reference, name, price_cents, active) VALUES
           (40, 21, 'SUS-1', 'Jarrón', 3000, 1),
           (41, NULL, 'OWN-1', 'Caja propia', 100, 1);
         CREATE TEMPORARY TABLE dev_audit_log (
           id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT NOT NULL, action VARCHAR(20) NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT,
           occurred_at DATETIME(3) NOT NULL);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let mine = "/api/v1/seller/products";

    // Only a collaborator reaches the seller panel.
    for (caller, kind) in [
        (CUSTOMER, AccountKind::Customer),
        (EMPLOYEE, AccountKind::Employee),
    ] {
        assert_eq!(
            call(&state, caller, kind, Method::GET, mine, None).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let (status, products) = call(
        &state,
        SELLER,
        AccountKind::Customer,
        Method::GET,
        mine,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(products, json!([]));

    // Publish.
    let (status, created) = call(
        &state,
        SELLER,
        AccountKind::Customer,
        Method::POST,
        mine,
        Some(
            json!({"reference": " SOL-1 ", "name": "Gafas de sol", "price_cents": 2500,
                    "vat_rate": 10, "stock": 4, "length_cm": 20, "width_cm": 15, "height_cm": 10}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_i64().unwrap();
    assert_eq!(
        created,
        json!({"id": id, "reference": "SOL-1", "name": "Gafas de sol", "description": null,
               "price_cents": 2500, "vat_rate": 10.0, "weight_g": null,
               "length_cm": 20, "width_cm": 15, "height_cm": 10, "stock": 4, "active": true})
    );
    let owner: (Option<i32>, bool) =
        sqlx::query_as("SELECT collaborator_id, is_own = 1 FROM dev_product WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(owner, (Some(20), false));

    // Bad input and a taken reference.
    for (body, expected) in [
        (
            json!({"reference": "X", "name": "Y"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"reference": "X", "name": "Y", "price_cents": 1, "seller": 21}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"reference": "OWN-1", "name": "Y", "price_cents": 1}),
            StatusCode::CONFLICT,
        ),
    ] {
        assert_eq!(
            call(
                &state,
                SELLER,
                AccountKind::Customer,
                Method::POST,
                mine,
                Some(body.clone())
            )
            .await
            .0,
            expected,
            "{body}"
        );
    }

    // A seller without an agreement in force cannot publish.
    let (status, error) = call(
        &state,
        SUSPENDED,
        AccountKind::Customer,
        Method::POST,
        mine,
        Some(json!({"reference": "SUS-2", "name": "Plato", "price_cents": 900})),
    )
    .await;
    assert_eq!(
        (status, error["code"].as_str()),
        (StatusCode::CONFLICT, Some("NO_AGREEMENT_IN_FORCE"))
    );

    // Edit: only the fields sent change.
    let path = format!("{mine}/{id}");
    let (status, edited) = call(
        &state,
        SELLER,
        AccountKind::Customer,
        Method::PATCH,
        &path,
        Some(
            json!({"description": "Polarizadas", "stock": null, "price_cents": 2700,
                    "length_cm": null, "width_cm": 16}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["description"], "Polarizadas");
    assert_eq!(edited["stock"], Value::Null);
    assert_eq!(edited["length_cm"], Value::Null);
    assert_eq!(edited["width_cm"], 16);
    assert_eq!(edited["height_cm"], 10);
    assert_eq!(edited["price_cents"], 2700);
    assert_eq!(edited["name"], "Gafas de sol");

    // Another seller's product, or an own one, is not found.
    for other in [40, 41] {
        assert_eq!(
            call(
                &state,
                SELLER,
                AccountKind::Customer,
                Method::PATCH,
                &format!("{mine}/{other}"),
                Some(json!({"name": "Mío"}))
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
    }

    // A suspended seller can take a product off sale, but not edit it.
    let suspended_path = format!("{mine}/40");
    assert_eq!(
        call(
            &state,
            SUSPENDED,
            AccountKind::Customer,
            Method::PATCH,
            &suspended_path,
            Some(json!({"name": "Jarrón azul"}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (status, withdrawn) = call(
        &state,
        SUSPENDED,
        AccountKind::Customer,
        Method::PATCH,
        &suspended_path,
        Some(json!({"active": false})),
    )
    .await;
    assert_eq!(
        (status, withdrawn["active"].as_bool()),
        (StatusCode::OK, Some(false))
    );

    // Once off the marketplace, only administration could bring it back.
    sqlx::query("UPDATE dev_product SET active = 0 WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, error) = call(
        &state,
        SELLER,
        AccountKind::Customer,
        Method::PATCH,
        &path,
        Some(json!({"active": true})),
    )
    .await;
    assert_eq!(
        (status, error["code"].as_str()),
        (StatusCode::CONFLICT, Some("PRODUCT_INACTIVE"))
    );

    // The list holds every own product, on sale or not.
    let (_, products) = call(
        &state,
        SELLER,
        AccountKind::Customer,
        Method::GET,
        mine,
        None,
    )
    .await;
    assert_eq!(products.as_array().unwrap().len(), 1);
    assert_eq!(products[0]["active"], false);

    // Every change is audited as the seller's user.
    let audit: Vec<(i32, String, i64)> = sqlx::query_as(
        "SELECT user_id, action, entity_id FROM dev_audit_log WHERE entity = 'product' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit,
        [
            (SELLER, "create".into(), id),
            (SELLER, "update".into(), id),
            (SUSPENDED, "update".into(), 40)
        ]
    );
}

async fn call(
    state: &AppState,
    caller: i32,
    kind: AccountKind,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let token = state.jwt.issue_for(caller, Purpose::Access, kind).unwrap();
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
