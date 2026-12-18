//! Daily dashboard (PAN-01): today's shipments and invoices, and the pending
//! tasks, each shown only to who holds the permission of its section.

use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::{Days, Utc};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn each_role_sees_the_summary_and_tasks_of_its_sections() {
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
    let today = domain::time::madrid_date(&Utc::now());
    let yesterday = today.checked_sub_days(Days::new(1)).unwrap();
    // 1: administrator. 2: logistics manager. 3: sales, no permission.
    // 4: administration, issues invoices and pays sellers. 5: holds billing
    // through a role of another department, which does not count.
    sqlx::raw_sql(&format!(
        "CREATE TEMPORARY TABLE dev_app_user (id INT PRIMARY KEY, type VARCHAR(20) NOT NULL,
           active TINYINT(1) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (1,'admin',1,NULL),(2,'employee',1,10),(3,'employee',1,30),
           (4,'employee',1,40),(5,'employee',1,30);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (2,10),(4,40),(5,40);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (2,2),(4,4),(5,5);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'shipments.manage',10),
           (2,'logistics.collaborators.approve',10),(3,'billing.issue',40),(4,'payouts.manage',40);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (2,1),(2,2),(4,3),(4,4),(5,3);
         CREATE TEMPORARY TABLE dev_alert (id BIGINT PRIMARY KEY AUTO_INCREMENT,
           department_id INT, user_id INT, is_read TINYINT(1) NOT NULL DEFAULT 0);
         INSERT INTO dev_alert (department_id, user_id, is_read) VALUES
           (10,NULL,0),(10,NULL,1),(NULL,2,0),(30,NULL,0);
         CREATE TEMPORARY TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,
           shipment_id INT NOT NULL, status VARCHAR(20) NOT NULL, changed_at DATETIME NOT NULL);
         INSERT INTO dev_shipment_status_history (shipment_id, status, changed_at) VALUES
           (1,'registered',UTC_TIMESTAMP()),(2,'registered',UTC_TIMESTAMP()),
           (3,'registered',UTC_TIMESTAMP() - INTERVAL 2 DAY),(3,'delivered',UTC_TIMESTAMP()),
           (4,'incident',UTC_TIMESTAMP()),(4,'out_for_delivery',UTC_TIMESTAMP()),
           (4,'incident',UTC_TIMESTAMP()),(5,'delivered',UTC_TIMESTAMP() - INTERVAL 2 DAY);
         CREATE TEMPORARY TABLE dev_invoice (id INT PRIMARY KEY, issue_date DATE NOT NULL,
           total_cents INT NOT NULL, voided TINYINT(1) NOT NULL);
         INSERT INTO dev_invoice VALUES (1,'{today}',12100,0),(2,'{today}',5000,0),
           (3,'{today}',999,1),(4,'{yesterday}',700,0);
         CREATE TEMPORARY TABLE dev_v_invoice (id INT PRIMARY KEY, status VARCHAR(7));
         INSERT INTO dev_v_invoice VALUES (1,'pending'),(2,'pending'),(3,'voided'),(4,'overdue');
         CREATE TEMPORARY TABLE dev_logistics_application (id INT PRIMARY KEY, status VARCHAR(10));
         INSERT INTO dev_logistics_application VALUES (1,'pending'),(2,'pending'),(3,'approved');
         CREATE TEMPORARY TABLE dev_sales_agreement (id INT PRIMARY KEY, status VARCHAR(12));
         INSERT INTO dev_sales_agreement VALUES (1,'negotiating'),(2,'agreed');
         CREATE TEMPORARY TABLE dev_customer_order (id INT PRIMARY KEY, status VARCHAR(20));
         INSERT INTO dev_customer_order VALUES (1,'delivered'),(2,'registered');
         CREATE TEMPORARY TABLE dev_v_order_line (id INT PRIMARY KEY, order_id INT,
           collaborator_id INT, payout_id INT);
         INSERT INTO dev_v_order_line VALUES (1,1,7,NULL),(2,1,7,NULL),(3,1,8,NULL),(4,1,9,3),
           (5,2,10,NULL);"
    ))
    .execute(&database)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), database.clone());
    let api = app(state.clone());
    let date = today.to_string();

    let (status, admin) = call(&api, &state, 1).await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert_eq!(
        admin,
        json!({
            "date": date,
            "shipments": {"registered": 2, "delivered": 1, "incidents": 1},
            "invoices": {"issued": 2, "issued_cents": 17100, "overdue": 1},
            "pending": [
                {"task": "unread_alerts", "count": 0},
                {"task": "collaborator_applications", "count": 2},
                {"task": "agreements_negotiating", "count": 1},
                {"task": "seller_payouts", "count": 2},
            ],
        })
    );

    let (_, logistics) = call(&api, &state, 2).await;
    assert_eq!(
        logistics,
        json!({
            "date": date,
            "shipments": {"registered": 2, "delivered": 1, "incidents": 1},
            "pending": [
                {"task": "unread_alerts", "count": 2},
                {"task": "collaborator_applications", "count": 2},
            ],
        })
    );

    let (_, sales) = call(&api, &state, 3).await;
    assert_eq!(
        sales,
        json!({"date": date, "pending": [{"task": "unread_alerts", "count": 1}]})
    );

    let (_, administration) = call(&api, &state, 4).await;
    assert_eq!(administration["invoices"]["issued"], 2);
    assert!(
        administration.get("shipments").is_none(),
        "{administration}"
    );
    assert_eq!(
        administration["pending"],
        json!([
            {"task": "unread_alerts", "count": 0},
            {"task": "seller_payouts", "count": 2},
        ])
    );

    let (_, other_department) = call(&api, &state, 5).await;
    assert!(
        other_department.get("invoices").is_none(),
        "{other_department}"
    );

    // A broken part leaves the rest of the Home working and is named.
    sqlx::raw_sql("DROP TEMPORARY TABLE dev_v_invoice; DROP TEMPORARY TABLE dev_v_order_line;")
        .execute(&database)
        .await
        .unwrap();
    let (status, degraded) = call(&api, &state, 1).await;
    assert_eq!(status, StatusCode::OK, "{degraded}");
    assert!(degraded.get("invoices").is_none(), "{degraded}");
    assert_eq!(degraded["shipments"]["registered"], 2);
    assert_eq!(
        degraded["unavailable"],
        json!(["invoices", "seller_payouts"])
    );
    assert_eq!(
        degraded["pending"],
        json!([
            {"task": "unread_alerts", "count": 0},
            {"task": "collaborator_applications", "count": 2},
            {"task": "agreements_negotiating", "count": 1},
        ])
    );

    let unauthenticated = api
        .clone()
        .oneshot(
            Request::get("/api/v1/dashboard/today")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
}

async fn call(api: &Router, state: &AppState, id: i32) -> (StatusCode, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::get("/api/v1/dashboard/today")
                .header(
                    "authorization",
                    format!("Bearer {}", state.jwt.issue(id, Purpose::Access).unwrap()),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}
