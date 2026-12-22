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

/// Parcels 101 and 102 are already on vans 1 and 2; the others wait in the
/// warehouse, except 4, which is only paid, and 6, which nobody has paid yet.
#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_warehouse_test"]
async fn suggests_a_vehicle_and_stores_the_operators_choice() {
    let url = std::env::var("WAREHOUSE_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_warehouse_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,email VARCHAR(150),active TINYINT(1),type VARCHAR(20),department_id INT);
         INSERT INTO dev_app_user VALUES (1,'logistics@amason.test',1,'employee',10),(2,'sales@amason.test',1,'employee',30);
         CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
         INSERT INTO dev_role VALUES (1,10);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY(user_id,role_id));
         INSERT INTO dev_user_role VALUES (1,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
         INSERT INTO dev_permission VALUES (1,'shipments.manage',10);
         CREATE TABLE dev_role_permission (role_id INT,permission_id INT,PRIMARY KEY(role_id,permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY,tracking_code VARCHAR(20),qr_code VARCHAR(64) UNIQUE,
           recipient_city VARCHAR(80),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,height_cm SMALLINT,
           destination_latitude DECIMAL(9,6),destination_longitude DECIMAL(9,6),suggested_vehicle_id INT NULL,
           updated_at DATETIME, order_id INT NULL, original_shipment_id INT NULL);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY,status VARCHAR(20),updated_at DATETIME,row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_customer_order (id,status) VALUES (10,'in_logistics');
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           user_id INT,latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,
           UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status,h.sequence AS status_sequence FROM dev_shipment s
           LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,
           data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY,plate_number VARCHAR(10),type VARCHAR(20),max_load_kg DECIMAL(7,2),
           max_volume_m3 DECIMAL(6,2),status ENUM('active','broken_down','in_workshop','decommissioned'));
         CREATE TABLE dev_vehicle_type (type VARCHAR(20) PRIMARY KEY,required_license ENUM('A','B','C') NOT NULL);
         INSERT INTO dev_vehicle_type VALUES ('motorbike','A'),('van','B'),('truck','C');
         CREATE TABLE dev_driver (id INT PRIMARY KEY,user_id INT,available TINYINT(1));
         CREATE TABLE dev_driver_license (driver_id INT,license ENUM('A','B','C'),PRIMARY KEY (driver_id,license));
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY AUTO_INCREMENT,vehicle_id INT,driver_id INT,assignment_date DATE,
           source ENUM('automatic','manual','rescue') NOT NULL DEFAULT 'manual',status ENUM('proposed','confirmed','cancelled'),
           active_key TINYINT AS (IF(status<>'cancelled' AND source<>'rescue',1,NULL)) VIRTUAL,
           UNIQUE KEY (vehicle_id,assignment_date,active_key),UNIQUE KEY (driver_id,assignment_date,active_key));
         -- 1 van near Malaga, 2 van near Seville, 3 motorbike (20 kg), 4 broken down, 5 unavailable driver,
         -- 6 no assignment today: its only free driver (6) holds an A licence, not the B a van needs
         INSERT INTO dev_vehicle VALUES (1,'1111AAA','van',500,NULL,'active'),(2,'2222BBB','van',500,NULL,'active'),
           (3,'3333CCC','motorbike',20,NULL,'active'),(4,'4444DDD','van',500,NULL,'broken_down'),
           (5,'5555EEE','van',500,NULL,'active'),(6,'6666FFF','van',500,NULL,'active');
         INSERT INTO dev_driver VALUES (1,1,1),(2,1,1),(3,1,1),(4,1,1),(5,1,0),(6,1,1);
         INSERT INTO dev_driver_license VALUES (1,'B'),(2,'B'),(3,'A'),(4,'B'),(5,'B'),(6,'A');
         INSERT INTO dev_vehicle_assignment (vehicle_id,driver_id,assignment_date,status)
           SELECT id,id,UTC_DATE(),'confirmed' FROM dev_vehicle WHERE id<=5;
         INSERT INTO dev_shipment (id,tracking_code,qr_code,recipient_city,weight_g,length_cm,width_cm,height_cm,destination_latitude,destination_longitude,suggested_vehicle_id,updated_at) VALUES
           (101,'AMS-101','AMS-101','Málaga',1000,10,10,10,36.73,-4.43,1,NOW()),
           (102,'AMS-102','AMS-102','Sevilla',1000,10,10,10,37.39,-5.99,2,NOW()),
           (1,'AMS-1','AMS-1','Málaga',2000,10,10,10,36.72,-4.42,NULL,NOW()),
           (6,'AMS-6','AMS-6','Huelva',500,10,10,10,37.26,-6.95,NULL,NOW()),
           (2,'AMS-2','AMS-2','Málaga',50000,10,10,10,36.72,-4.42,NULL,NOW()),
           (3,'AMS-3','AMS-3','Madrid',500,NULL,NULL,NULL,NULL,NULL,NULL,NOW()),
           (4,'AMS-4','AMS-4','Málaga',500,10,10,10,36.72,-4.42,NULL,NOW()),
           (5,'AMS-5','AMS-5','Huelva',500,10,10,10,37.26,-6.95,NULL,NOW());
         UPDATE dev_shipment SET order_id=10 WHERE id=1;
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (101,1,'assigned',NOW()),(102,1,'assigned',NOW()),(1,1,'in_warehouse',NOW()),(2,1,'in_warehouse',NOW()),
           (3,1,'in_warehouse',NOW()),(4,1,'paid',NOW()),(5,1,'in_warehouse',NOW()),
           (6,1,'registered',NOW());",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    let mut events = state.events.subscribe();
    let api = app(state.clone());
    let scan = "/api/v1/warehouse/scan";

    // Permissions: no token, and an employee without the permission.
    let (status, _) = call(
        &api,
        &state,
        None,
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-1"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &api,
        &state,
        Some(2),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-1"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // The van that already goes to Malaga wins; broken-down, unavailable and
    // unassigned vehicles never show up, and the motorbike is listed last.
    let (status, found) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":" AMS-1 "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["shipment"]["tracking_code"], "AMS-1");
    assert_eq!(found["suggested_vehicle"]["plate_number"], "1111AAA");
    let others: Vec<i64> = found["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_i64().unwrap())
        .collect();
    assert_eq!(others, vec![2, 3]);

    // 50 kg does not fit the motorbike (20 kg).
    let (_, heavy) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-2"})),
    )
    .await;
    let heavy_ids: Vec<i64> = std::iter::once(&heavy["suggested_vehicle"])
        .chain(heavy["alternatives"].as_array().unwrap())
        .map(|v| v["id"].as_i64().unwrap())
        .collect();
    assert_eq!(heavy_ids, vec![1, 2]);

    // Parcels in other states and unknown codes are refused.
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-6"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "SHIPMENT_NOT_IN_WAREHOUSE");
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"NOPE"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":""})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A parcel without coordinates still gets a suggestion.
    let (_, unlocated) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-3"})),
    )
    .await;
    assert!(unlocated["suggested_vehicle"].is_object());

    // The operator can pick a vehicle the system did not suggest...
    let assign = |id: i32| format!("/api/v1/warehouse/shipments/{id}/assignment");
    let (status, assigned) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &assign(1),
        Some(json!({"vehicle_id":2})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");
    assert_eq!(assigned["status"], "assigned");
    assert_eq!(assigned["vehicle"]["plate_number"], "2222BBB");
    let stored: (i32, String) = sqlx::query_as(
        "SELECT suggested_vehicle_id,CAST(status AS CHAR) FROM dev_v_shipment WHERE id=1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (2, "assigned".into()));
    // Existing parcels already in the warehouse when the API was upgraded
    // must count as picked up as soon as the operator assigns them.
    let order_status: String =
        sqlx::query_scalar("SELECT status FROM dev_customer_order WHERE id=10")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(order_status, "shipped");
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentStatusChanged { shipment_id: 1, ref to, .. } if to == "assigned"
    ));
    // ...but not one that is out of service, without a driver, or too small.
    for vehicle in [4, 5, 6] {
        let (status, body) = call(
            &api,
            &state,
            Some(1),
            "POST",
            &assign(3),
            Some(json!({"vehicle_id":vehicle})),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["code"], "VEHICLE_NOT_AVAILABLE");
    }
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &assign(2),
        Some(json!({"vehicle_id":3})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "VEHICLE_OVERLOADED");
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &assign(6),
        Some(json!({"vehicle_id":1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &assign(999),
        Some(json!({"vehicle_id":1})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // What a van already carries counts: van 1 holds parcel 101 (1 kg), so a
    // 2 kg parcel no longer fits once the van can only carry 2.5 kg. The
    // parcel was assigned to van 2 before, which a new choice replaces.
    sqlx::query("UPDATE dev_vehicle SET max_load_kg=2.5 WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &assign(1),
        Some(json!({"vehicle_id":1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "VEHICLE_OVERLOADED");

    // The first scan of a paid parcel receives it and proposes a vehicle at
    // once; the second one finds it already in the warehouse.
    for received in [true, false] {
        let (status, found) = call(
            &api,
            &state,
            Some(1),
            "POST",
            scan,
            Some(json!({"qr_code":"AMS-4"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{found}");
        assert_eq!(found["received"], received);
        assert_eq!(found["shipment"]["status"], "in_warehouse");
        assert!(found["suggested_vehicle"].is_object());
    }
    let history: Vec<(String, Option<i32>)> = sqlx::query_as(
        "SELECT CAST(status AS CHAR),user_id FROM dev_shipment_status_history WHERE shipment_id=4 ORDER BY sequence",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        [("paid".into(), None), ("in_warehouse".into(), Some(1))]
    );
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentStatusChanged { shipment_id: 4, ref to, .. } if to == "in_warehouse"
    ));

    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity='shipment_assignment' AND entity_id=1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // Nobody assigns drivers by hand (#526): a driver who joins with a B
    // licence gets the free van 6 on the next scan, and van 6 is offered.
    sqlx::raw_sql(
        "INSERT INTO dev_driver VALUES (7,1,1);
         INSERT INTO dev_driver_license VALUES (7,'B');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, found) = call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-5"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let offered: Vec<i64> = std::iter::once(&found["suggested_vehicle"])
        .chain(found["alternatives"].as_array().unwrap())
        .map(|v| v["id"].as_i64().unwrap())
        .collect();
    assert!(offered.contains(&6), "{found}");
    let automatic: Vec<(i32, i32, String)> = sqlx::query_as(
        "SELECT vehicle_id,driver_id,CAST(status AS CHAR) FROM dev_vehicle_assignment WHERE source='automatic'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(automatic, vec![(6, 7, "confirmed".into())]);
    // The next scan finds them paired and adds nothing.
    call(
        &api,
        &state,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-5"})),
    )
    .await;
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_vehicle_assignment")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 6);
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
