use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::events::DomainEvent;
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
           destination_latitude DECIMAL(9,6),destination_longitude DECIMAL(9,6),suggested_vehicle_id INT NULL,
           weight_g INT NOT NULL DEFAULT 500,length_cm SMALLINT,width_cm SMALLINT,height_cm SMALLINT,
           sender_name VARCHAR(150),sender_address VARCHAR(200),collect_at_sender TINYINT(1) NOT NULL DEFAULT 0,drop_off_pickup_point_id INT NULL,sender_postal_code CHAR(5),sender_city VARCHAR(80),sender_latitude DECIMAL(9,6),sender_longitude DECIMAL(9,6));
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status FROM dev_shipment s
           LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY,plate_number VARCHAR(10),status ENUM('active','broken_down','in_workshop','decommissioned'),
           type VARCHAR(20) NOT NULL DEFAULT 'van',max_load_kg DECIMAL(7,2) NOT NULL DEFAULT 500,max_volume_m3 DECIMAL(6,2));
         INSERT INTO dev_vehicle (id,plate_number,status) VALUES (1,'1111AAA','active'),(2,'2222BBB','active'),(3,'3333CCC','active');
         CREATE TABLE dev_driver (id INT PRIMARY KEY,user_id INT,available TINYINT(1) NOT NULL DEFAULT 1);
         CREATE TABLE dev_driver_license (driver_id INT,license VARCHAR(5));
         CREATE TABLE dev_vehicle_type (type VARCHAR(20) PRIMARY KEY,required_license VARCHAR(5));
         INSERT INTO dev_vehicle_type VALUES ('van','B');
         INSERT INTO dev_driver (id,user_id) VALUES (1,11),(2,12),(3,13);
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY,vehicle_id INT,driver_id INT,assignment_date DATE,
           source ENUM('automatic','manual','rescue') NOT NULL DEFAULT 'manual',status ENUM('proposed','confirmed','cancelled'));
         INSERT INTO dev_vehicle_assignment SELECT id,id,id,UTC_DATE() + INTERVAL 0 DAY,'manual','confirmed' FROM dev_vehicle;
         CREATE TABLE dev_route (id INT AUTO_INCREMENT PRIMARY KEY,assignment_id INT,status ENUM('proposed','confirmed','in_progress','closed') NOT NULL DEFAULT 'proposed',
           confirmed_by INT,confirmed_at DATETIME,started_at DATETIME,finished_at DATETIME,code VARCHAR(32),UNIQUE KEY dev_uq_route_code (code));
         CREATE TABLE dev_route_stop (id INT AUTO_INCREMENT PRIMARY KEY,route_id INT,stop_order SMALLINT,
           type ENUM('delivery','pickup','pickup_point'),shipment_id INT,pickup_point_id INT,
           status ENUM('pending','done','cancelled','failed','reassigned'),estimated_time DATETIME,UNIQUE KEY (route_id,stop_order));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500));
         INSERT INTO dev_setting VALUES ('routes.departure_time','23:00'),('routes.delivery_minutes','10');
         -- Van 1: three parcels along the equator (far, near and a shop in between); van 2: one; van 3: none.
         INSERT INTO dev_shipment (id,tracking_code,recipient_name,recipient_address,recipient_city,pickup_point_id,
             destination_latitude,destination_longitude,suggested_vehicle_id) VALUES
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
    assert!(van1["code"].as_str().unwrap().starts_with("R-"));
    assert_ne!(van1["code"], routes[1]["code"]);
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
        Some(json!({"code":again[1]["code"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "DUPLICATE_ROUTE_CODE");
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &route_url,
        Some(json!({"code":"new-route"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["code"], "NEW-ROUTE");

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

    home_collections_are_added_to_the_routes(&api, &state).await;
}

/// Goes on from the test above: van 1 has a confirmed route, so the parcels to
/// collect are shared out among vans 2 and 3, which have none.
async fn home_collections_are_added_to_the_routes(api: &Router, state: &AppState) {
    let pool = &state.database;
    let propose = "/api/v1/routes/propose";
    // 201 and 202 wait at home. 203 is not paid yet and 204 is dropped off by its sender.
    sqlx::raw_sql(
        "INSERT INTO dev_shipment (id,tracking_code,recipient_name,recipient_address,recipient_city,
             destination_latitude,destination_longitude,sender_name,sender_address,sender_city,
             collect_at_sender,drop_off_pickup_point_id,sender_latitude,sender_longitude) VALUES
           (201,'AMS-201','To','Far away','Marbella',0,0.90,'Irene','Home street 1','Torremolinos',1,NULL,0,0.01),
           (202,'AMS-202','To','Far away','Marbella',0,0.90,'Juan','Home street 2','Málaga',1,NULL,NULL,NULL),
           (203,'AMS-203','To','Far away','Marbella',0,0.90,'Eva','Home street 3','Málaga',1,NULL,NULL,NULL),
           (204,'AMS-204','To','Far away','Marbella',0,0.90,'Luis','Home street 4','Málaga',0,5,NULL,NULL);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES
           (201,1,'paid'),(202,1,'paid'),(203,1,'registered'),(204,1,'paid');",
    )
    .execute(pool)
    .await
    .unwrap();
    let collections = |routes: &Value| -> Vec<(i64, i64)> {
        routes
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|route| {
                let vehicle = route["vehicle"]["id"].as_i64().unwrap();
                route["stops"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|stop| stop["type"] == "pickup")
                    .map(move |stop| (vehicle, stop["shipment_id"].as_i64().unwrap()))
            })
            .collect()
    };
    let (status, routes) = call(api, state, Some(1), "POST", propose, None).await;
    assert_eq!(status, StatusCode::OK, "{routes}");
    let shared = collections(&routes);
    assert_eq!(shared.len(), 2, "{routes}");
    assert!(shared.iter().all(|(vehicle, _)| *vehicle != 1), "{routes}");
    let first = routes
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|route| route["stops"].as_array().unwrap())
        .find(|stop| stop["shipment_id"] == 201)
        .unwrap();
    assert_eq!(
        (&first["name"], &first["address"], &first["city"]),
        (
            &json!("Irene"),
            &json!("Home street 1"),
            &json!("Torremolinos")
        )
    );
    // Asking again shares them out again, without doubling any.
    let (_, again) = call(api, state, Some(1), "POST", propose, None).await;
    assert_eq!(collections(&again), shared);

    // The afternoon: the collection route is over, one parcel is already in the
    // warehouse and the same van gets its delivery route.
    let van = shared[0].0;
    sqlx::raw_sql(&format!(
        "UPDATE dev_route_stop SET status='done' WHERE shipment_id IN (201,202);
         UPDATE dev_route SET status='closed' WHERE id IN (
           SELECT route_id FROM dev_route_stop WHERE shipment_id IN (201,202));
         UPDATE dev_shipment SET suggested_vehicle_id={van} WHERE id=201;
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES (201,2,'assigned');"
    ))
    .execute(pool)
    .await
    .unwrap();
    let (status, afternoon) = call(api, state, Some(1), "POST", propose, None).await;
    assert_eq!(status, StatusCode::OK, "{afternoon}");
    // A collected parcel is not collected twice, although 202 is still `paid`.
    assert!(collections(&afternoon).is_empty(), "{afternoon}");
    let delivery = afternoon
        .as_array()
        .unwrap()
        .iter()
        .find(|route| route["vehicle"]["id"] == van)
        .unwrap();
    assert_eq!(stop_ids(delivery), vec![201]);
    assert_eq!(delivery["stops"][0]["type"], "delivery");
    assert_eq!(delivery["stops"][0]["address"], "Far away");

    // A started route whose only parcel is cancelled does not hold the van.
    let id = delivery["id"].as_i64().unwrap();
    sqlx::raw_sql(&format!(
        "UPDATE dev_route SET status='in_progress',started_at=UTC_TIMESTAMP() WHERE id={id};
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status) VALUES (201,3,'cancelled');"
    ))
    .execute(pool)
    .await
    .unwrap();
    let (status, last) = call(api, state, Some(1), "POST", propose, None).await;
    assert_eq!(status, StatusCode::OK, "{last}");
    let closed: (String, bool) = sqlx::query_as(
        "SELECT CAST(status AS CHAR),finished_at IS NOT NULL FROM dev_route WHERE id=?",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(closed, ("closed".to_owned(), true));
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
