//! Sales agreements and their negotiation (MKT-02), against MariaDB with the
//! constraints, generated key and view of the real schema.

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

const ADMIN: i32 = 1;
const MANAGER: i32 = 2;
const CLERK: i32 = 3;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_agreements_test"]
async fn administration_negotiates_and_ends_agreements() {
    let url = std::env::var("AGREEMENTS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_agreements_test");
    // The agreement tables, checks, generated key, trigger and view are copied
    // from docs/database/0000_baseline.sql; the rest is the minimum around them.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, active TINYINT(1) NOT NULL, type VARCHAR(20) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (1,1,'admin',NULL),(2,1,'employee',30),(3,1,'employee',30);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,30);
         CREATE TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (2,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'marketplace.agreements.manage',30);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT, user_id INT, action VARCHAR(20), entity VARCHAR(50),
           entity_id BIGINT, data_before LONGTEXT, data_after LONGTEXT, occurred_at DATETIME(3));
         CREATE TABLE dev_collaborator (id INT PRIMARY KEY, active TINYINT(1) NOT NULL DEFAULT 1,
           legal_name VARCHAR(150) NOT NULL, trade_name VARCHAR(150), tax_id VARCHAR(15) NOT NULL);
         INSERT INTO dev_collaborator VALUES (10,1,'Textile Paths SL','Senda Textil','B10'),
           (11,0,'Closed Shop SL',NULL,'B11'),(12,1,'Amason Direct SL',NULL,'B12');
         CREATE TABLE dev_document (id INT PRIMARY KEY);
         INSERT INTO dev_document VALUES (50);
         CREATE TABLE dev_sales_agreement (
           id INT NOT NULL AUTO_INCREMENT,
           collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL DEFAULT 'negotiating',
           accepted_sequence INT DEFAULT NULL,
           end_date DATE DEFAULT NULL,
           contract_document_id INT DEFAULT NULL,
           negotiated_by INT DEFAULT NULL,
           status_reason VARCHAR(255) DEFAULT NULL,
           created_at DATETIME NOT NULL DEFAULT current_timestamp(),
           updated_at DATETIME NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
           current_key TINYINT GENERATED ALWAYS AS (CASE WHEN status = 'negotiating' THEN 1 WHEN status IN ('agreed','suspended') THEN 2 END) VIRTUAL,
           row_version INT NOT NULL DEFAULT 0,
           PRIMARY KEY (id),
           UNIQUE KEY uq_sales_agreement_current (collaborator_id, current_key),
           KEY fk_sales_agreement_accepted_step (id, accepted_sequence),
           FOREIGN KEY (collaborator_id) REFERENCES dev_collaborator (id),
           FOREIGN KEY (contract_document_id) REFERENCES dev_document (id),
           FOREIGN KEY (negotiated_by) REFERENCES dev_app_user (id),
           CONSTRAINT chk1 CHECK (status IN ('negotiating','rejected') = (accepted_sequence IS NULL)),
           CONSTRAINT chk2 CHECK (status IN ('negotiating','rejected') OR contract_document_id IS NOT NULL AND negotiated_by IS NOT NULL),
           CONSTRAINT chk3 CHECK (status NOT IN ('rejected','suspended','terminated') OR status_reason IS NOT NULL),
           CONSTRAINT chk4 CHECK (status <> 'terminated' OR end_date IS NOT NULL));
         CREATE TABLE dev_sales_negotiation_step (
           agreement_id INT NOT NULL,
           sequence INT NOT NULL,
           proposed_by ENUM('amason','collaborator') NOT NULL,
           commission_pct DECIMAL(5,2) NOT NULL,
           payout_day TINYINT NOT NULL,
           start_date DATE NOT NULL,
           comment VARCHAR(500) DEFAULT NULL,
           recorded_by INT DEFAULT NULL,
           created_at DATETIME NOT NULL DEFAULT current_timestamp(),
           PRIMARY KEY (agreement_id, sequence),
           FOREIGN KEY (agreement_id) REFERENCES dev_sales_agreement (id),
           FOREIGN KEY (recorded_by) REFERENCES dev_app_user (id) ON DELETE SET NULL,
           CHECK (sequence > 0), CHECK (commission_pct BETWEEN 0 AND 100), CHECK (payout_day BETWEEN 1 AND 31));
         ALTER TABLE dev_sales_agreement ADD FOREIGN KEY (id, accepted_sequence)
           REFERENCES dev_sales_negotiation_step (agreement_id, sequence);
         CREATE TRIGGER dev_trg_sales_negotiation_step_insert BEFORE INSERT ON dev_sales_negotiation_step
         FOR EACH ROW BEGIN
           DECLARE v_status VARCHAR(20);
           SELECT status INTO v_status FROM dev_sales_agreement WHERE id = NEW.agreement_id LOCK IN SHARE MODE;
           IF v_status <> 'negotiating' THEN
             SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'This agreement is not being negotiated';
           END IF;
         END;
         CREATE VIEW dev_v_sales_agreement AS SELECT a.id, a.collaborator_id, a.status, a.accepted_sequence, a.end_date,
           a.contract_document_id, a.negotiated_by, a.status_reason, a.created_at, a.updated_at, a.current_key, a.row_version,
           s.sequence AS terms_sequence, s.commission_pct, s.payout_day, s.start_date,
           a.status = 'agreed' AND s.start_date <= utc_date() AND (a.end_date IS NULL OR a.end_date >= utc_date()) AS in_force
         FROM dev_sales_agreement a LEFT JOIN dev_sales_negotiation_step s ON s.agreement_id = a.id
           AND s.sequence = COALESCE(a.accepted_sequence, (SELECT MAX(x.sequence) FROM dev_sales_negotiation_step x WHERE x.agreement_id = a.id));",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let client = app(state.clone());
    let terms = json!({"collaborator_id":10,"commission_pct":12.5,"payout_day":5,
                       "start_date":"2026-01-01","comment":"First offer"});

    // The choices of a new negotiation: active collaborators, by the name shown.
    let sellers = "/api/v1/agreements/sellers";
    let (status, _) = call(&client, &state, CLERK, "GET", sellers, &Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(&client, &state, MANAGER, "GET", sellers, &Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!([{"id":12,"name":"Amason Direct SL","tax_id":"B12"},
               {"id":10,"name":"Senda Textil","tax_id":"B10"}])
    );

    // Only administration with the permission, or the administrator.
    let (status, _) = call(&client, &state, CLERK, "POST", "/api/v1/agreements", &terms).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        "/api/v1/agreements",
        &json!({"collaborator_id":11,"commission_pct":10,"payout_day":5,"start_date":"2026-01-01"}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an inactive collaborator cannot negotiate"
    );
    let (status, _) = call(&client, &state, MANAGER, "POST", "/api/v1/agreements",
        &json!({"collaborator_id":10,"commission_pct":10.001,"payout_day":5,"start_date":"2026-01-01"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        "/api/v1/agreements",
        &terms,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["id"].as_i64().unwrap();
    assert_eq!(body["status"], "negotiating");
    assert_eq!(body["steps"].as_array().unwrap().len(), 1);
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        "/api/v1/agreements",
        &terms,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "AGREEMENT_ALREADY_NEGOTIATING");

    // The seller answers, administration records it, and counters again.
    let counter = json!({"proposed_by":"collaborator","commission_pct":9,"payout_day":10,"start_date":"2026-01-01"});
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/proposals"),
        &counter,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let last = json!({"proposed_by":"amason","commission_pct":10.25,"payout_day":10,"start_date":"2026-01-01","comment":"Final"});
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/proposals"),
        &last,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let steps = body["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[1]["proposed_by"], "collaborator");
    assert_eq!(
        steps[0]["commission_pct"], 12.5,
        "earlier proposals are kept"
    );
    assert_eq!(body["commission_pct"], 10.25);
    assert_eq!(body["in_force"], false);

    // A signed contract is required, and the last proposal becomes the terms.
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/agree"),
        &json!({"contract_document_id":99}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/agree"),
        &json!({"contract_document_id":50}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "agreed");
    assert_eq!(body["accepted_sequence"], 3);
    assert_eq!(body["negotiated_by"], MANAGER);
    assert_eq!(body["payout_day"], 10);
    assert_eq!(body["in_force"], true);
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/proposals"),
        &last,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an agreed agreement is not negotiated"
    );

    // Suspending needs a reason and takes the agreement out of force.
    let path = format!("/api/v1/agreements/{id}/suspend");
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &path,
        &json!({"reason":"  "}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &path,
        &json!({"reason":"Late deliveries"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "suspended");
    assert_eq!(body["in_force"], false);

    // A new negotiation cannot be agreed while the suspended one is in place.
    let (_, second) = call(&client, &state, ADMIN, "POST", "/api/v1/agreements", &terms).await;
    let second = second["id"].as_i64().unwrap();
    let (status, body) = call(
        &client,
        &state,
        ADMIN,
        "POST",
        &format!("/api/v1/agreements/{second}/agree"),
        &json!({"contract_document_id":50}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "AGREEMENT_ALREADY_IN_PLACE");

    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/terminate"),
        &json!({"reason":"Breach"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "terminated");
    assert!(body["end_date"].is_string());
    assert_eq!(body["in_force"], false);
    let (status, _) = call(
        &client,
        &state,
        MANAGER,
        "POST",
        &format!("/api/v1/agreements/{id}/suspend"),
        &json!({"reason":"Again"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, body) = call(
        &client,
        &state,
        ADMIN,
        "POST",
        &format!("/api/v1/agreements/{second}/reject"),
        &json!({"reason":"No deal"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status_reason"], "No deal");

    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "GET",
        "/api/v1/agreements?collaborator_id=10&status=terminated",
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 1);
    let (status, body) = call(
        &client,
        &state,
        MANAGER,
        "GET",
        &format!("/api/v1/agreements/{id}"),
        &Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["steps"].as_array().unwrap().len(), 3);

    // Every change is in the audit log.
    let entries: Vec<(String, i32)> = sqlx::query_as(
        "SELECT action, user_id FROM dev_audit_log WHERE entity = 'sales_agreement' AND entity_id = ? ORDER BY id",
    )
    .bind(id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<&str> = entries.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(
        actions,
        ["create", "update", "update", "update", "update", "update"]
    );
    assert!(entries.iter().all(|(_, user)| *user == MANAGER));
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
