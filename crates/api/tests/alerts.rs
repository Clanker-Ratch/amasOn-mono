//! Role alerts (NOT-01): domain events become one alert per user, and each
//! user lists and reads only their own.

use std::time::Duration;

use api::{
    AppState,
    alerts::spawn_alert_writer,
    app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::events::DomainEvent;
use serde_json::Value;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn events_become_alerts_that_each_user_lists_and_reads() {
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
    // 1: logistics, sees the live map. 2: customer service, also sees it.
    // 3: logistics manager, approves applications. 4: sales, sees nothing.
    // 5: inactive with the live map. 6: holds the live map through a role of
    // another department, which does not count.
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (id INT PRIMARY KEY, type VARCHAR(20) NOT NULL,
           active TINYINT(1) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (1,'employee',1,10),(2,'employee',1,20),(3,'employee',1,10),
           (4,'employee',1,30),(5,'employee',0,10),(6,'employee',1,30);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,10),(2,20),(3,10),(4,30),(6,10);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (1,1),(2,2),(3,1),(3,3),(4,4),(5,1),(6,6);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'tracking.view',NULL),(2,'logistics.collaborators.approve',10),
           (3,'customers.manage',30);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1),(2,1),(3,2),(4,3),(6,1);
         CREATE TEMPORARY TABLE dev_alert (id BIGINT PRIMARY KEY AUTO_INCREMENT,
           type ENUM('low_stock','non_payment','pending_invoice','route_deviation','invalid_id',
             'delivery_cancellation','pending_return','data_modified','vehicle_breakdown','vehicle_stopped',
             'vehicle_service_due','logistics_application','sales_negotiation') NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT NOT NULL, message VARCHAR(255) NOT NULL,
           department_id INT, user_id INT, is_read TINYINT(1) NOT NULL DEFAULT 0,
           created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);
         INSERT INTO dev_alert (type, entity, entity_id, message, department_id, created_at)
           VALUES ('pending_invoice','invoice',8,'Invoice 8 is pending',30,'2026-12-01 09:00:00');",
    )
    .execute(&database)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), database.clone());
    let api = app(state.clone());
    spawn_alert_writer(&state.events, database.clone());

    state.events.publish(
        None,
        DomainEvent::ShipmentCancelled {
            shipment_id: 42,
            during_delivery: true,
        },
    );
    state.events.publish(
        None,
        DomainEvent::ShipmentCancelled {
            shipment_id: 43,
            during_delivery: false,
        },
    );
    state.events.publish(
        None,
        DomainEvent::VehicleDeviated {
            vehicle: "van-3".into(),
            route_id: 7,
            distance_m: 2500,
        },
    );
    state.events.publish(
        None,
        DomainEvent::LogisticsApplicationSubmitted {
            application_id: 5,
            collaborator_id: 9,
            service: "driver".into(),
        },
    );
    wait_for_alerts(&database, 7).await;

    let (status, logistics) = call(&api, &state, 1, "GET", "/api/v1/alerts").await;
    assert_eq!(status, StatusCode::OK, "{logistics}");
    assert_eq!(logistics["unread"], 2);
    assert_eq!(
        types(&logistics),
        ["route_deviation", "delivery_cancellation"]
    );
    assert_eq!(logistics["alerts"][1]["entity"], "shipment");
    assert_eq!(logistics["alerts"][1]["entity_id"], 42);
    assert_eq!(logistics["alerts"][1]["is_read"], false);
    assert!(
        logistics["alerts"][1]["created_at"]
            .as_str()
            .unwrap()
            .ends_with(":00"),
        "{logistics}"
    );

    let (_, service) = call(&api, &state, 2, "GET", "/api/v1/alerts").await;
    assert_eq!(
        types(&service),
        ["route_deviation", "delivery_cancellation"]
    );
    let (_, manager) = call(&api, &state, 3, "GET", "/api/v1/alerts").await;
    assert_eq!(
        types(&manager),
        [
            "logistics_application",
            "route_deviation",
            "delivery_cancellation"
        ]
    );
    // Sales gets no tracking alert, but sees its department's invoice alert.
    let (_, sales) = call(&api, &state, 4, "GET", "/api/v1/alerts").await;
    assert_eq!(types(&sales), ["pending_invoice"]);
    let (_, other_department) = call(&api, &state, 6, "GET", "/api/v1/alerts").await;
    assert_eq!(types(&other_department), ["pending_invoice"]);

    // Reading one's own alert leaves the colleagues' copies unread.
    let own = logistics["alerts"][1]["id"].as_i64().unwrap();
    let read = format!("/api/v1/alerts/{own}/read");
    assert_eq!(
        call(&api, &state, 1, "POST", &read).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 1, "POST", &read).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&api, &state, 2, "POST", &read).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, logistics) = call(&api, &state, 1, "GET", "/api/v1/alerts").await;
    assert_eq!(logistics["unread"], 1);
    assert_eq!(logistics["alerts"][1]["is_read"], true);
    let (_, unread) = call(&api, &state, 1, "GET", "/api/v1/alerts?unread=true").await;
    assert_eq!(types(&unread), ["route_deviation"]);
    let (_, service) = call(&api, &state, 2, "GET", "/api/v1/alerts").await;
    assert_eq!(service["unread"], 2);

    assert_eq!(
        call(&api, &state, 1, "POST", "/api/v1/alerts/abc/read")
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let anonymous = api
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/alerts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
}

/// The writer works in the background: wait until it has written them.
async fn wait_for_alerts(database: &MySqlPool, expected: i64) {
    for _ in 0..100 {
        let written: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM dev_alert WHERE user_id IS NOT NULL")
                .fetch_one(database)
                .await
                .unwrap();
        if written == expected {
            return;
        }
        assert!(written < expected, "{written} alerts, expected {expected}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the alerts were not written");
}

fn types(list: &Value) -> Vec<&str> {
    list["alerts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|alert| alert["type"].as_str().unwrap())
        .collect()
}

async fn call(
    api: &Router,
    state: &AppState,
    id: i32,
    method: &str,
    path: &str,
) -> (StatusCode, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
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
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    (status, value)
}
