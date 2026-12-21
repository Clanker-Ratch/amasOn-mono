use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::{
    events::{DomainEvent, EventEnvelope, StoredEvent},
    jwt::{AccessGrant, AccountKind, now},
    revocations::Revocations,
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

fn stop_ids(route: &Value) -> Vec<i64> {
    route["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stop| stop["shipment_id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_routing_test"]
async fn proposes_reorders_and_confirms_routes() {
    let url = std::env::var("ROUTING_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_routing_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,email VARCHAR(150),name VARCHAR(80),last_name VARCHAR(120),
           active TINYINT(1),type VARCHAR(20),department_id INT);
         INSERT INTO dev_app_user VALUES (1,'manager@amason.test','Manager',NULL,1,'employee',10),
           (2,'sales@amason.test','Sales',NULL,1,'employee',30),
           (11,'driver1@amason.test','Ana','Driver',1,'employee',10),(12,'driver2@amason.test','Ben',NULL,1,'employee',10),
           (13,'driver3@amason.test','Cris',NULL,1,'employee',10);
         CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
         INSERT INTO dev_role VALUES (1,10);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY(user_id,role_id));
         INSERT INTO dev_user_role VALUES (1,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
         INSERT INTO dev_permission VALUES (1,'shipments.manage',10);
         CREATE TABLE dev_role_permission (role_id INT,permission_id INT,PRIMARY KEY(role_id,permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,
           data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_warehouse (id INT PRIMARY KEY,latitude DECIMAL(9,6),longitude DECIMAL(9,6),active TINYINT(1));
         INSERT INTO dev_warehouse VALUES (1,0,0,1);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),city VARCHAR(80),
           latitude DECIMAL(9,6),longitude DECIMAL(9,6));
         INSERT INTO dev_pickup_point VALUES (5,'Corner shop','Shop street 1','Málaga',0,0.05);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY,tracking_code VARCHAR(20),recipient_name VARCHAR(150),
           recipient_address VARCHAR(200),recipient_city VARCHAR(80),pickup_point_id INT NULL,
           destination_latitude DECIMAL(9,6),destination_longitude DECIMAL(9,6),suggested_vehicle_id INT NULL);
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status FROM dev_shipment s
           LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY,plate_number VARCHAR(10),status ENUM('active','broken_down','in_workshop','decommissioned'));
         INSERT INTO dev_vehicle VALUES (1,'1111AAA','active'),(2,'2222BBB','active'),(3,'3333CCC','active');
         CREATE TABLE dev_driver (id INT PRIMARY KEY,user_id INT);
         INSERT INTO dev_driver VALUES (1,11),(2,12),(3,13);
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY,vehicle_id INT,driver_id INT,assignment_date DATE,
           source ENUM('automatic','manual','rescue') NOT NULL DEFAULT 'manual',status ENUM('proposed','confirmed','cancelled'));
         INSERT INTO dev_vehicle_assignment SELECT id,id,id,UTC_DATE() + INTERVAL 0 DAY,'manual','confirmed' FROM dev_vehicle;
         CREATE TABLE dev_route (id INT AUTO_INCREMENT PRIMARY KEY,assignment_id INT,status ENUM('proposed','confirmed','in_progress','closed') NOT NULL DEFAULT 'proposed',
           confirmed_by INT,confirmed_at DATETIME);
         CREATE TABLE dev_route_stop (id INT AUTO_INCREMENT PRIMARY KEY,route_id INT,stop_order SMALLINT,
           type ENUM('delivery','pickup','pickup_point'),shipment_id INT,pickup_point_id INT,
           status ENUM('pending','done','cancelled','failed','reassigned'),estimated_time DATETIME,UNIQUE KEY (route_id,stop_order));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500));
         INSERT INTO dev_setting VALUES ('routes.departure_time','23:00'),('routes.delivery_minutes','10');
         -- Van 1: three parcels along the equator (far, near and a shop in between); van 2: one; van 3: none.
         INSERT INTO dev_shipment VALUES
           (101,'AMS-101','Far','Far street','Madrid',NULL,0,0.20,1),
           (102,'AMS-102','Near','Near street','Madrid',NULL,0,0.02,1),
           (103,'AMS-103','Shop','','Málaga',5,NULL,NULL,1),
           (104,'AMS-104','Other','Other street','Sevilla',NULL,0,0.10,2),
           (105,'AMS-105','Waiting','Waiting street','Sevilla',NULL,0,0.30,NULL),
           (106,'AMS-106','Cancelled','Cancelled street','Sevilla',NULL,0,0.30,2);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES
           (101,1,'assigned'),(102,1,'assigned'),(103,1,'assigned'),(104,1,'assigned'),(105,1,'in_warehouse'),(106,1,'cancelled');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let mut events = state.events.subscribe();
    let api = app(state.clone());
    let propose = "/api/v1/routes/propose";

    let (status, _) = call(&api, &state, None, "POST", propose, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&api, &state, Some(2), "POST", propose, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        "/api/v1/routes/propose?date=tomorrow",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        "/api/v1/routes/propose?date=2020-01-01",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // One proposed route per vehicle that has parcels, ordered from the warehouse outwards.
    let (status, routes) = call(&api, &state, Some(1), "POST", propose, None).await;
    assert_eq!(status, StatusCode::OK, "{routes}");
    let routes = routes.as_array().unwrap();
    assert_eq!(routes.len(), 2, "the van without parcels gets no route");
    let van1 = &routes[0];
    assert_eq!(van1["status"], "proposed");
    assert_eq!(van1["vehicle"]["plate_number"], "1111AAA");
    assert_eq!(van1["driver"]["name"], "Ana Driver");
    assert_eq!(stop_ids(van1), vec![102, 103, 101]);
    assert_eq!(van1["stops"][1]["type"], "pickup_point");
    assert_eq!(van1["stops"][1]["name"], "Corner shop");
    assert_eq!(stop_ids(&routes[1]), vec![104]);

    // Every stop has an arrival time, later than the one before it by at
    // least the configured 10 minutes at each stop (RUT-03).
    let times: Vec<chrono::DateTime<chrono::FixedOffset>> = van1["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stop| {
            chrono::DateTime::parse_from_rfc3339(stop["estimated_time"].as_str().unwrap()).unwrap()
        })
        .collect();
    assert!(
        times
            .windows(2)
            .all(|pair| (pair[1] - pair[0]).num_minutes() >= 10),
        "{times:?}"
    );
    // The route of today leaves at 23:00 Madrid at the earliest, never in the past.
    assert!(times[0] > chrono::Utc::now() - chrono::Duration::minutes(1));

    // Asking again recalculates and picks up parcels assigned meanwhile.
    sqlx::query("UPDATE dev_shipment SET suggested_vehicle_id=2 WHERE id=105")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES (105,2,'assigned')")
        .execute(&pool).await.unwrap();
    let (_, again) = call(&api, &state, Some(1), "POST", propose, None).await;
    assert_eq!(again.as_array().unwrap().len(), 2);
    assert_eq!(stop_ids(&again[1]), vec![104, 105]);
    let (_, listed) = call(&api, &state, Some(1), "GET", "/api/v1/routes", None).await;
    assert_eq!(listed, again);
    sqlx::query("CREATE TABLE dev_customer_order (id INT PRIMARY KEY)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../docs/database/0025_add_store_fulfilment.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let standalone =
        shipments_api::access::routes(pool.clone(), state.jwt.clone(), Revocations::default());
    let grant = AccessGrant {
        department_id: Some(10),
        permissions: vec!["shipments.manage".into()],
    };
    let access = state
        .jwt
        .issue_access(1, AccountKind::Employee, grant, now())
        .unwrap();
    let request = || {
        Request::builder()
            .uri("/api/v1/routes")
            .header("authorization", format!("Bearer {access}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        standalone
            .clone()
            .oneshot(request())
            .await
            .unwrap()
            .status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    for (user_id, name, email) in [
        (11, "Ana Driver", "driver1@amason.test"),
        (12, "Ben", "driver2@amason.test"),
    ] {
        shipments_api::directory::apply(
            &pool,
            StoredEvent {
                id: user_id as u64,
                envelope: EventEnvelope::new(
                    DomainEvent::UserProfileChanged {
                        user_id,
                        name: name.into(),
                        email: email.into(),
                        active: true,
                    },
                    None,
                    chrono::Utc::now(),
                ),
            },
        )
        .await
        .unwrap();
    }
    let reply = standalone.oneshot(request()).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let actual: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 262144).await.unwrap()).unwrap();
    assert_eq!(actual, listed);

    // A departure that has already passed today means "now": the vehicle
    // cannot leave in the past, so no stop is expected before this moment.
    sqlx::query(
        "UPDATE dev_setting SET setting_value='00:01' WHERE setting_key='routes.departure_time'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let asked = chrono::Utc::now();
    let (_, late) = call(&api, &state, Some(1), "POST", propose, None).await;
    for route in late.as_array().unwrap() {
        let first = route["stops"][0]["estimated_time"].as_str().unwrap();
        let first = chrono::DateTime::parse_from_rfc3339(first).unwrap();
        assert!(
            first >= asked - chrono::Duration::seconds(1),
            "{first} < {asked}"
        );
        assert!(first < asked + chrono::Duration::minutes(60));
    }
    let again = late;

    // The manager reorders; the stops sent must be exactly those of the route.
    // Recalculating makes new stops, so the ids come from the last answer.
    let van1 = &again[0];
    let id = van1["id"].as_i64().unwrap();
    let route_url = format!("/api/v1/routes/{id}");
    let stop = |index: usize| van1["stops"][index]["id"].as_i64().unwrap();
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"stops":[stop(0),stop(1)]})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "STOPS_CHANGED");
    let (status, body) = call(&api, &state, Some(1), "PATCH", &route_url, Some(json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"status":"in_progress"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, reordered) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"stops":[stop(2),stop(1),stop(0)]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reordered}");
    assert_eq!(stop_ids(&reordered), vec![101, 103, 102]);
    assert_eq!(reordered["status"], "proposed");
    let (status, _) = call(
        &api,
        &state,
        Some(2),
        "PATCH",
        &route_url,
        Some(json!({"status":"confirmed"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        "/api/v1/routes/999",
        Some(json!({"status":"confirmed"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Confirming publishes the event and freezes the route.
    let before_confirming = chrono::Utc::now();
    let (status, confirmed) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"status":"confirmed"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    assert_eq!(confirmed["status"], "confirmed");
    // Confirming recalculates from now, because the 00:01 departure is long gone.
    let first = confirmed["stops"][0]["estimated_time"].as_str().unwrap();
    let first = chrono::DateTime::parse_from_rfc3339(first).unwrap();
    assert!(
        first >= before_confirming - chrono::Duration::seconds(1),
        "{first}"
    );
    assert_eq!(stop_ids(&confirmed), vec![101, 103, 102]);
    assert_eq!(
        events.recv().await.unwrap().event,
        DomainEvent::RouteConfirmed {
            route_id: id as u64,
            vehicle: "1111AAA".into(),
            driver: "driver1@amason.test".into()
        }
    );
    let saved: (Option<i32>, bool) =
        sqlx::query_as("SELECT confirmed_by,confirmed_at IS NOT NULL FROM dev_route WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(saved, (Some(1), true));
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"stops":[stop(0),stop(1),stop(2)]})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "ROUTE_NOT_PROPOSED");

    // A confirmed route is not recalculated, and its parcels do not go on a second route.
    let (_, third) = call(&api, &state, Some(1), "POST", propose, None).await;
    assert_eq!(third[0]["status"], "confirmed");
    assert_eq!(stop_ids(&third[0]), vec![101, 103, 102]);
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_route WHERE assignment_id=1 AND status<>'closed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open, 1);

    // A proposal with nothing left to deliver disappears.
    sqlx::query("INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES (104,2,'cancelled'),(105,3,'cancelled')")
        .execute(&pool).await.unwrap();
    let (_, last) = call(&api, &state, Some(1), "POST", propose, None).await;
    assert_eq!(last.as_array().unwrap().len(), 1);
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity IN ('route','route_stops')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(audited >= 4);

    // The independent service performs the same mutation while staging the
    // management audit and confirmation in its own outbox.
    sqlx::raw_sql("CREATE TABLE dev_event (id BIGINT PRIMARY KEY AUTO_INCREMENT,type VARCHAR(64),data JSON,
        actor VARCHAR(150),source VARCHAR(40),occurred_at DATETIME(3),published_at DATETIME(3));
        INSERT INTO dev_shipment VALUES (107,'AMS-107','Test','Test street','Sevilla',NULL,0,0.12,2);
        INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES (107,1,'assigned');")
        .execute(&pool).await.unwrap();
    shipments_api::directory::apply(
        &pool,
        StoredEvent {
            id: 99,
            envelope: EventEnvelope::new(
                DomainEvent::UserProfileChanged {
                    user_id: 1,
                    name: "Manager".into(),
                    email: "manager@amason.test".into(),
                    active: true,
                },
                None,
                chrono::Utc::now(),
            ),
        },
    )
    .await
    .unwrap();
    let standalone =
        shipments_api::access::routes(pool.clone(), state.jwt.clone(), Revocations::default());
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/routes/propose")
        .header("authorization", format!("Bearer {access}"))
        .body(Body::empty())
        .unwrap();
    let response = standalone.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let routes: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 262144).await.unwrap()).unwrap();
    assert_eq!(routes[0]["status"], "confirmed");
    assert_eq!(stop_ids(&routes[0]), vec![101, 103, 102]);
    assert_eq!(stop_ids(&routes[1]), vec![107]);
    let second = routes[1]["id"].as_i64().unwrap();
    let request = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/routes/{second}"))
        .header("authorization", format!("Bearer {access}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"status":"confirmed"}"#))
        .unwrap();
    let response = standalone.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let events: Vec<String> =
        sqlx::query_scalar("SELECT type FROM dev_event WHERE source='shipments-api' ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        events,
        [
            "user.audit_recorded",
            "user.audit_recorded",
            "route.confirmed"
        ]
    );
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity IN ('route','route_stops')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, audited);
}

async fn call(
    api: &Router,
    state: &AppState,
    user: Option<i32>,
    method: &str,
    path: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(id) = user {
        request = request.header(
            "authorization",
            format!("Bearer {}", state.jwt.issue(id, Purpose::Access).unwrap()),
        );
    }
    let response = api
        .clone()
        .oneshot(
            request
                .body(payload.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 262144).await.unwrap();
    let value = serde_json::from_slice(&body)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned()));
    (status, value)
}
