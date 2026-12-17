//! A seller sees its own sales, payouts and agreement (SEL-02).

use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const EMPLOYEE: i32 = 1;
/// A customer whose collaborator has an agreement in force.
const SELLER: i32 = 7;
/// A collaborator with no agreement at all.
const NEWCOMER: i32 = 8;
/// A customer that is not a collaborator.
const CUSTOMER: i32 = 9;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn a_seller_sees_only_its_own_sales_payouts_and_agreement() {
    let url =
        std::env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    // One connection that holds temporary tables, so this test can share the
    // CI database with others and leave nothing behind. A temporary table
    // cannot back a view, so the two views are tables with the same columns.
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
         CREATE TEMPORARY TABLE dev_v_sales_agreement (
           id INT PRIMARY KEY, collaborator_id INT NOT NULL, status VARCHAR(20) NOT NULL,
           accepted_sequence INT, end_date DATE, contract_document_id INT, status_reason VARCHAR(255),
           current_key TINYINT, commission_pct DECIMAL(5,2), payout_day TINYINT, start_date DATE,
           in_force INT);
         INSERT INTO dev_v_sales_agreement VALUES
           (29, 20, 'terminated', 1, '2025-12-31', 70, 'Ended by agreement', NULL, 10.00, 1, '2025-01-01', 0),
           (30, 20, 'agreed', 2, NULL, 77, NULL, 2, 12.50, 5, '2026-01-01', 1);
         CREATE TEMPORARY TABLE dev_sales_negotiation_step (
           agreement_id INT, sequence INT, proposed_by VARCHAR(20), commission_pct DECIMAL(5,2),
           payout_day TINYINT, start_date DATE, comment VARCHAR(500));
         INSERT INTO dev_sales_negotiation_step VALUES
           (29, 1, 'amason', 10.00, 1, '2025-01-01', NULL),
           (30, 1, 'amason', 15.00, 5, '2026-01-01', 'First offer'),
           (30, 2, 'collaborator', 12.50, 5, '2026-01-01', NULL);
         CREATE TEMPORARY TABLE dev_product (id INT PRIMARY KEY, reference VARCHAR(40), name VARCHAR(150));
         INSERT INTO dev_product VALUES (1, 'SOL-1', 'Gafas de sol'), (2, 'BOL-1', 'Bolso');
         CREATE TEMPORARY TABLE dev_customer_order (
           id INT PRIMARY KEY, number VARCHAR(20), order_date DATE, status VARCHAR(20));
         INSERT INTO dev_customer_order VALUES
           (1, 'P-1', '2026-12-01', 'delivered'), (2, 'P-2', '2026-12-02', 'in_logistics'),
           (3, 'P-3', '2026-11-10', 'delivered');
         CREATE TEMPORARY TABLE dev_seller_payout (
           id INT PRIMARY KEY, collaborator_id INT, paid_at DATETIME, transfer_reference VARCHAR(40));
         INSERT INTO dev_seller_payout VALUES (1, 20, '2026-11-15 10:00:00', 'TR-1'),
           (2, 21, '2026-11-16 10:00:00', 'TR-2');
         CREATE TEMPORARY TABLE dev_v_order_line (
           id INT PRIMARY KEY, order_id INT, product_id INT, quantity INT, unit_price_cents INT,
           collaborator_id INT, commission_pct DECIMAL(5,2), payout_id INT);
         INSERT INTO dev_v_order_line VALUES
           (1, 1, 1, 2, 1000, 20, 12.50, NULL),
           (2, 1, 2, 1, 333, 20, 12.50, NULL),
           (3, 2, 1, 1, 9999, 20, 12.50, NULL),
           (4, 3, 1, 3, 1000, 20, 15.00, 1),
           (5, 1, 2, 1, 5000, 21, 10.00, NULL),
           (6, 3, 2, 1, 700, 21, 10.00, 2);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());

    // Only a collaborator reaches the seller panel.
    for path in ["sales", "payouts", "agreement"] {
        for (caller, kind) in [
            (CUSTOMER, AccountKind::Customer),
            (EMPLOYEE, AccountKind::Employee),
        ] {
            assert_eq!(
                get(&state, caller, kind, &format!("/api/v1/seller/{path}"))
                    .await
                    .0,
                StatusCode::FORBIDDEN,
                "{path}"
            );
        }
    }

    // Sales: only its own lines, newest order first, with the commission of
    // each line rounded to the cent.
    let (status, sales) = get(
        &state,
        SELLER,
        AccountKind::Customer,
        "/api/v1/seller/sales",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines: Vec<(i64, &str, i64, i64, i64)> = sales
        .as_array()
        .unwrap()
        .iter()
        .map(|sale| {
            (
                sale["line_id"].as_i64().unwrap(),
                sale["order_status"].as_str().unwrap(),
                sale["sales_cents"].as_i64().unwrap(),
                sale["commission_cents"].as_i64().unwrap(),
                sale["amount_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            (3, "in_logistics", 9999, 1250, 8749),
            (2, "delivered", 333, 42, 291),
            (1, "delivered", 2000, 250, 1750),
            (4, "delivered", 3000, 450, 2550),
        ]
    );
    assert_eq!(
        sales[1],
        json!({"line_id": 2, "order_number": "P-1", "order_date": "2026-12-01",
               "order_status": "delivered", "reference": "BOL-1", "product_name": "Bolso",
               "quantity": 1, "unit_price_cents": 333, "sales_cents": 333, "commission_pct": 12.5,
               "commission_cents": 42, "amount_cents": 291, "payout_id": null})
    );
    assert_eq!(sales[3]["payout_id"], 1);
    let (_, from) = get(
        &state,
        SELLER,
        AccountKind::Customer,
        "/api/v1/seller/sales?from=2026-12-01&limit=2&offset=1",
    )
    .await;
    assert_eq!(from.as_array().unwrap().len(), 2);
    assert_eq!(from[0]["line_id"], 2);
    let (_, none) = get(
        &state,
        NEWCOMER,
        AccountKind::Customer,
        "/api/v1/seller/sales?before=2026-11-01",
    )
    .await;
    assert_eq!(none, json!([]));
    for query in [
        "limit=0",
        "limit=101",
        "from=yesterday",
        "from=2026-12-02&before=2026-12-02",
        "seller=21",
    ] {
        assert_eq!(
            get(
                &state,
                SELLER,
                AccountKind::Customer,
                &format!("/api/v1/seller/sales?{query}")
            )
            .await
            .0,
            StatusCode::BAD_REQUEST,
            "{query}"
        );
    }

    // Payouts: what it is owed (delivered, not paid) and what it was paid.
    let (status, payouts) = get(
        &state,
        SELLER,
        AccountKind::Customer,
        "/api/v1/seller/payouts",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let pending = &payouts["pending"];
    assert_eq!(
        (
            pending["sales_count"].as_i64(),
            pending["sales_cents"].as_i64(),
            pending["commission_cents"].as_i64(),
            pending["amount_cents"].as_i64(),
            pending["first_sale_date"].as_str(),
            pending["last_sale_date"].as_str(),
            pending["payout_day"].as_i64(),
        ),
        (
            Some(2),
            Some(2333),
            Some(292),
            Some(2041),
            Some("2026-12-01"),
            Some("2026-12-01"),
            Some(5)
        )
    );
    assert!(
        pending["next_payout_date"]
            .as_str()
            .unwrap()
            .ends_with("-05")
    );
    assert_eq!(
        payouts["payouts"],
        json!([{"id": 1, "paid_at": "2026-11-15T11:00:00+01:00", "transfer_reference": "TR-1",
                "sales_count": 1, "sales_cents": 3000, "commission_cents": 450, "amount_cents": 2550,
                "first_sale_date": "2026-11-10", "last_sale_date": "2026-11-10"}])
    );
    let (_, later) = get(
        &state,
        SELLER,
        AccountKind::Customer,
        "/api/v1/seller/payouts?from=2026-12-01T00:00:00%2B01:00",
    )
    .await;
    assert_eq!(later["payouts"], json!([]));
    let (_, newcomer) = get(
        &state,
        NEWCOMER,
        AccountKind::Customer,
        "/api/v1/seller/payouts",
    )
    .await;
    assert_eq!(newcomer["pending"]["sales_count"], 1);
    assert_eq!(newcomer["pending"]["next_payout_date"], Value::Null);
    assert_eq!(newcomer["payouts"].as_array().unwrap().len(), 1);
    assert_eq!(newcomer["payouts"][0]["transfer_reference"], "TR-2");
    assert_eq!(
        get(
            &state,
            SELLER,
            AccountKind::Customer,
            "/api/v1/seller/payouts?from=2026-12-01"
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Agreement: the one in force, with its negotiation.
    let (status, agreement) = get(
        &state,
        SELLER,
        AccountKind::Customer,
        "/api/v1/seller/agreement",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        agreement,
        json!({"id": 30, "status": "agreed", "in_force": true, "commission_pct": 12.5,
               "payout_day": 5, "start_date": "2026-01-01", "end_date": null,
               "status_reason": null, "contract_document_id": 77,
               "steps": [
                 {"sequence": 1, "proposed_by": "amason", "commission_pct": 15.0, "payout_day": 5,
                  "start_date": "2026-01-01", "comment": "First offer"},
                 {"sequence": 2, "proposed_by": "collaborator", "commission_pct": 12.5, "payout_day": 5,
                  "start_date": "2026-01-01", "comment": null}]})
    );
    // A seller that never had one gets 404.
    assert_eq!(
        get(
            &state,
            NEWCOMER,
            AccountKind::Customer,
            "/api/v1/seller/agreement"
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

async fn get(state: &AppState, caller: i32, kind: AccountKind, path: &str) -> (StatusCode, Value) {
    let token = state.jwt.issue_for(caller, Purpose::Access, kind).unwrap();
    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .uri(path)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
