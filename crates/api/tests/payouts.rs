//! Seller payouts (PAG-04), against MariaDB with the views, checks and unique
//! key of the real schema.

use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const MANAGER: i32 = 2;
const CLERK: i32 = 3;
const PENDING: &str = "/api/v1/seller-payouts/pending";
const PAYOUTS: &str = "/api/v1/seller-payouts";

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_payouts_test"]
async fn administration_pays_delivered_sales_once() {
    let url = std::env::var("PAYOUTS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_payouts_test");
    // The payout, order line and agreement columns, checks and views are
    // copied from docs/database/0000_baseline.sql; the rest is the minimum
    // around them.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150) NOT NULL, active TINYINT(1) NOT NULL,
           type VARCHAR(20) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (1,'admin@amason.test',1,'admin',NULL),
           (2,'payouts@amason.test',1,'employee',30),(3,'clerk@amason.test',1,'employee',30);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,30);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (2,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'payouts.manage',30);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT, action VARCHAR(20), entity VARCHAR(50),
           entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3));
         CREATE TABLE dev_collaborator (id INT PRIMARY KEY, tax_id VARCHAR(15) NOT NULL, legal_name VARCHAR(150) NOT NULL,
           trade_name VARCHAR(150), iban VARCHAR(34), active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_collaborator VALUES (10,'B11111111','Alfa Comercio SL','Alfa','ES9121000418450200051332',1),
           (11,'B22222222','Beta SL',NULL,NULL,1),(12,'B33333333','Gamma SL',NULL,NULL,1);
         CREATE TABLE dev_sales_agreement (id INT PRIMARY KEY, collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL, accepted_sequence INT,
           end_date DATE, contract_document_id INT, negotiated_by INT, status_reason VARCHAR(255),
           created_at DATETIME NOT NULL DEFAULT current_timestamp(), updated_at DATETIME NOT NULL DEFAULT current_timestamp(),
           current_key TINYINT, row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_sales_negotiation_step (agreement_id INT NOT NULL, sequence INT NOT NULL,
           commission_pct DECIMAL(5,2) NOT NULL, payout_day TINYINT NOT NULL, start_date DATE NOT NULL,
           PRIMARY KEY (agreement_id, sequence));
         INSERT INTO dev_sales_agreement (id, collaborator_id, status, accepted_sequence) VALUES (100,10,'agreed',2),(101,12,'terminated',1);
         INSERT INTO dev_sales_negotiation_step VALUES (100,1,15.00,1,'2026-01-01'),(100,2,12.50,5,'2026-01-01'),(101,1,10.00,20,'2026-01-01');
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY, order_date DATE NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned') NOT NULL);
         INSERT INTO dev_customer_order VALUES (1,'2026-12-01','delivered'),(2,'2026-12-02','in_logistics'),
           (3,'2026-12-03','cancelled'),(4,'2026-12-10','delivered'),(5,'2026-12-11','returned');
         CREATE TABLE dev_seller_payout (
           id INT NOT NULL AUTO_INCREMENT,
           collaborator_id INT NOT NULL,
           created_at DATETIME NOT NULL DEFAULT current_timestamp(),
           paid_at DATETIME DEFAULT NULL,
           transfer_reference VARCHAR(40) DEFAULT NULL,
           recorded_by INT DEFAULT NULL,
           PRIMARY KEY (id),
           UNIQUE KEY dev_uq_seller_payout_transfer_reference (transfer_reference),
           FOREIGN KEY (collaborator_id) REFERENCES dev_collaborator (id),
           FOREIGN KEY (recorded_by) REFERENCES dev_app_user (id),
           CONSTRAINT dev_seller_payout_chk1 CHECK (paid_at IS NULL = (transfer_reference IS NULL)
             AND paid_at IS NULL = (recorded_by IS NULL)));
         CREATE TABLE dev_order_line (
           id INT NOT NULL AUTO_INCREMENT,
           order_id INT NOT NULL,
           product_id INT NOT NULL,
           quantity INT NOT NULL,
           unit_price_cents INT NOT NULL,
           vat_rate DECIMAL(5,2) NOT NULL,
           agreement_id INT DEFAULT NULL,
           payout_id INT DEFAULT NULL,
           PRIMARY KEY (id),
           FOREIGN KEY (order_id) REFERENCES dev_customer_order (id),
           FOREIGN KEY (agreement_id) REFERENCES dev_sales_agreement (id),
           FOREIGN KEY (payout_id) REFERENCES dev_seller_payout (id),
           CONSTRAINT dev_order_line_chk3 CHECK (payout_id IS NULL OR agreement_id IS NOT NULL));
         INSERT INTO dev_order_line (order_id, product_id, quantity, unit_price_cents, vat_rate, agreement_id) VALUES
           (1,1,2,1000,21,100),(1,2,1,333,21,100),(2,1,1,9999,21,100),(3,1,1,9999,21,100),
           (4,3,1,5000,21,101),(4,4,1,700,21,NULL),(5,1,1,9999,21,100);
         CREATE VIEW dev_v_order_line AS SELECT l.id, l.order_id, l.product_id, l.quantity, l.unit_price_cents, l.vat_rate,
           l.agreement_id, l.payout_id, a.collaborator_id, s.commission_pct
         FROM dev_order_line l LEFT JOIN dev_sales_agreement a ON a.id = l.agreement_id
           LEFT JOIN dev_sales_negotiation_step s ON s.agreement_id = a.id AND s.sequence = a.accepted_sequence;
         CREATE VIEW dev_v_sales_agreement AS SELECT a.id, a.collaborator_id, a.status, a.accepted_sequence, a.end_date,
           a.contract_document_id, a.negotiated_by, a.status_reason, a.created_at, a.updated_at, a.current_key, a.row_version,
           s.sequence AS terms_sequence, s.commission_pct, s.payout_day, s.start_date,
           a.status = 'agreed' AND s.start_date <= utc_date() AND (a.end_date IS NULL OR a.end_date >= utc_date()) AS in_force
         FROM dev_sales_agreement a LEFT JOIN dev_sales_negotiation_step s ON s.agreement_id = a.id
           AND s.sequence = COALESCE(a.accepted_sequence, (SELECT MAX(x.sequence) FROM dev_sales_negotiation_step x WHERE x.agreement_id = a.id));
         CREATE VIEW dev_v_seller_payout AS SELECT p.id, p.collaborator_id, p.created_at, p.paid_at, p.transfer_reference, p.recorded_by,
           CAST(COALESCE(SUM(l.quantity * l.unit_price_cents), 0) AS SIGNED) AS sales_cents,
           CAST(COALESCE(SUM(ROUND(l.quantity * l.unit_price_cents * l.commission_pct / 100, 0)), 0) AS SIGNED) AS commission_cents,
           CAST(COALESCE(SUM(l.quantity * l.unit_price_cents - ROUND(l.quantity * l.unit_price_cents * l.commission_pct / 100, 0)), 0) AS SIGNED) AS amount_cents
         FROM dev_seller_payout p LEFT JOIN dev_v_order_line l ON l.payout_id = p.id GROUP BY p.id;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let client = app(state.clone());

    // Only administration with the permission, or the administrator.
    let (status, _) = call(&client, &state, CLERK, "GET", PENDING, &Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&client, &state, CLERK, "GET", PAYOUTS, &Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Only delivered sales are owed: not those on their way, cancelled or
    // returned, nor a line without a seller.
    let (status, pending) = call(&client, &state, MANAGER, "GET", PENDING, &Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        pending,
        json!([
            {"collaborator_id":10,"legal_name":"Alfa Comercio SL","trade_name":"Alfa","tax_id":"B11111111",
             "iban_last4":"1332","payout_day":5,"sales_count":2,"sales_cents":2333,
             // 12.5 % of 20.00 € and of 3.33 € (41.625 cents, rounded per line).
             "commission_cents":292,"amount_cents":2041,
             "first_sale_date":"2026-12-01","last_sale_date":"2026-12-01"},
            {"collaborator_id":12,"legal_name":"Gamma SL","trade_name":null,"tax_id":"B33333333",
             "iban_last4":null,"payout_day":20,"sales_count":1,"sales_cents":5000,
             "commission_cents":500,"amount_cents":4500,
             "first_sale_date":"2026-12-10","last_sale_date":"2026-12-10"}
        ])
    );

    let pay = |collaborator: i32, reference: &str, amount: i64| json!({"collaborator_id":collaborator,"transfer_reference":reference,"amount_cents":amount});
    for (body, expected) in [
        (pay(10, "TR-1", 2000), StatusCode::CONFLICT),
        (pay(10, "   ", 2041), StatusCode::BAD_REQUEST),
        (pay(999, "TR-1", 0), StatusCode::NOT_FOUND),
        (pay(11, "TR-1", 0), StatusCode::CONFLICT),
    ] {
        let (status, _) = call(&client, &state, MANAGER, "POST", PAYOUTS, &body).await;
        assert_eq!(status, expected, "{body}");
    }

    let (status, paid) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        PAYOUTS,
        &pay(10, " TR-1 ", 2041),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(paid["transfer_reference"], "TR-1");
    assert_eq!(paid["recorded_by_email"], "payouts@amason.test");
    assert_eq!(paid["sales_count"], 2);
    assert_eq!(paid["amount_cents"], 2041);
    assert!(paid["paid_at"].as_str().unwrap().ends_with("+01:00"));
    let id = paid["id"].as_i64().unwrap();
    // The view of the schema gives the same amount.
    let view_amount: i64 =
        sqlx::query_scalar("SELECT amount_cents FROM dev_v_seller_payout WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(view_amount, 2041);

    // A sale is paid once.
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        PAYOUTS,
        &pay(10, "TR-9", 2041),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "PAYOUT_NOTHING_PENDING");
    let (_, pending) = call(&client, &state, MANAGER, "GET", PENDING, &Value::Null).await;
    assert_eq!(pending.as_array().unwrap().len(), 1);
    assert_eq!(pending[0]["collaborator_id"], 12);

    // A transfer pays one payout; the administrator passes as always.
    let (status, body) = call(&client, &state, 1, "POST", PAYOUTS, &pay(12, "TR-1", 4500)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "PAYOUT_REFERENCE_TAKEN");
    let (status, _) = call(&client, &state, 1, "POST", PAYOUTS, &pay(12, "TR-2", 4500)).await;
    assert_eq!(status, StatusCode::CREATED);

    // History, newest first, with its filters.
    let (status, history) = call(&client, &state, MANAGER, "GET", PAYOUTS, &Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let references: Vec<&str> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|payout| payout["transfer_reference"].as_str().unwrap())
        .collect();
    assert_eq!(references, ["TR-2", "TR-1"]);
    assert_eq!(history[1]["first_sale_date"], "2026-12-01");
    assert_eq!(history[0]["recorded_by_email"], "admin@amason.test");
    for (query, expected) in [
        ("?collaborator=10", vec!["TR-1"]),
        ("?limit=1", vec!["TR-2"]),
        ("?limit=1&offset=1", vec!["TR-1"]),
        ("?from=2099-01-01T00:00:00%2B01:00", vec![]),
        ("?before=2000-01-01T00:00:00Z", vec![]),
    ] {
        let (status, body) = call(
            &client,
            &state,
            MANAGER,
            "GET",
            &format!("{PAYOUTS}{query}"),
            &Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{query}");
        let found: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|payout| payout["transfer_reference"].as_str().unwrap())
            .collect();
        assert_eq!(found, expected, "{query}");
    }
    for query in ["?from=2026-12-01", "?limit=0", "?limit=101", "?unknown=1"] {
        let (status, _) = call(
            &client,
            &state,
            MANAGER,
            "GET",
            &format!("{PAYOUTS}{query}"),
            &Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
    }

    // Each payout is in the audit log with the lines it paid.
    let entries: Vec<(i32, String)> = sqlx::query_as(
        "SELECT user_id, data_after FROM dev_audit_log
         WHERE entity = 'seller_payout' AND action = 'create' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, MANAGER);
    let first: Value = serde_json::from_str(&entries[0].1).unwrap();
    assert_eq!(first["order_line_ids"], json!([1, 2]));
    assert_eq!(first["amount_cents"], 2041);
}

async fn call(
    client: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    path: &str,
    body: &Value,
) -> (StatusCode, Value) {
    let body = if body.is_null() {
        Body::empty()
    } else {
        Body::from(body.to_string())
    };
    let response = client
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(
                    "authorization",
                    format!("Bearer {}", state.jwt.issue(user, Purpose::Access).unwrap()),
                )
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}
