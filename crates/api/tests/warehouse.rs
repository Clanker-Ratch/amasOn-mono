use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::{
    events::DomainEvent,
    jwt::{AccessGrant, now},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

/// Parcels 101 and 102 are already on vans 1 and 2; the others wait in the
/// warehouse, except 4, which is only paid.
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
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
    for target in [Target::Monolith, Target::Standalone] {
        setup(&pool, target).await;
        scenario(&pool, &state, target).await;
        sqlx::raw_sql(
            "DROP VIEW dev_v_shipment;
             DROP TABLE dev_app_user,dev_role,dev_user_role,dev_permission,dev_role_permission,dev_shipment,
               dev_shipment_status_history,dev_audit_log,dev_vehicle,dev_vehicle_type,dev_driver,
               dev_driver_license,dev_vehicle_assignment;
             DROP TABLE IF EXISTS dev_shipment_user,dev_event;",
        )
        .execute(&pool)
        .await
        .unwrap();
    }
}

/// The monolith and the extracted shipments-api must behave the same.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Monolith,
    Standalone,
}

async fn setup(pool: &sqlx::MySqlPool, target: Target) {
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
           updated_at DATETIME);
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
         INSERT INTO dev_shipment VALUES
           (101,'AMS-101','AMS-101','Málaga',1000,10,10,10,36.73,-4.43,1,NOW()),
           (102,'AMS-102','AMS-102','Sevilla',1000,10,10,10,37.39,-5.99,2,NOW()),
           (1,'AMS-1','AMS-1','Málaga',2000,10,10,10,36.72,-4.42,NULL,NOW()),
           (2,'AMS-2','AMS-2','Málaga',50000,10,10,10,36.72,-4.42,NULL,NOW()),
           (3,'AMS-3','AMS-3','Madrid',500,NULL,NULL,NULL,NULL,NULL,NULL,NOW()),
           (4,'AMS-4','AMS-4','Málaga',500,10,10,10,36.72,-4.42,NULL,NOW()),
           (5,'AMS-5','AMS-5','Huelva',500,10,10,10,37.26,-6.95,NULL,NOW());
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (101,1,'assigned',NOW()),(102,1,'assigned',NOW()),(1,1,'in_warehouse',NOW()),(2,1,'in_warehouse',NOW()),
           (3,1,'in_warehouse',NOW()),(4,1,'paid',NOW()),(5,1,'in_warehouse',NOW());",
    )
    .execute(pool)
    .await
    .unwrap();
    if target == Target::Standalone {
        // The service's own read model of users and its event outbox.
        sqlx::raw_sql(
            "CREATE TABLE dev_shipment_user (user_id INT PRIMARY KEY,name VARCHAR(201),email VARCHAR(150),
               active BOOLEAN,event_id BIGINT UNSIGNED);
             INSERT INTO dev_shipment_user VALUES (1,'Logistics','logistics@amason.test',1,1),
               (2,'Sales','sales@amason.test',1,1);
             CREATE TABLE dev_event (id BIGINT PRIMARY KEY AUTO_INCREMENT,type VARCHAR(64),data JSON,
               actor VARCHAR(150),occurred_at DATETIME(3),source VARCHAR(40),published_at DATETIME(3));",
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn scenario(pool: &sqlx::MySqlPool, state: &AppState, target: Target) {
    let mut events = state.events.subscribe();
    let api = match target {
        Target::Monolith => app(state.clone()),
        Target::Standalone => shipments_api::access::routes(
            pool.clone(),
            state.jwt.clone(),
            domain::revocations::Revocations::default(),
        ),
    };
    let scan = "/api/v1/warehouse/scan";

    // Permissions: no token, and an employee without the permission.
    let (status, _) = call(
        &api,
        state,
        target,
        None,
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-1"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &api,
        state,
        target,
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
        state,
        target,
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
        state,
        target,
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
        state,
        target,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-4"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "SHIPMENT_NOT_IN_WAREHOUSE");
    let (status, _) = call(
        &api,
        state,
        target,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"NOPE"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &api,
        state,
        target,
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
        state,
        target,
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
        state,
        target,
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
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored, (2, "assigned".into()));
    if target == Target::Monolith {
        assert!(matches!(
            events.recv().await.unwrap().event,
            DomainEvent::ShipmentStatusChanged { shipment_id: 1, ref to, .. } if to == "assigned"
        ));
    } else {
        let staged: Vec<(String, String)> = sqlx::query_as(
            "SELECT type,CAST(data AS CHAR) FROM dev_event WHERE source='shipments-api' ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let kinds: Vec<&str> = staged.iter().map(|(kind, _)| kind.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "user.audit_recorded",
                "shipment.status_changed",
                "user.audit_recorded"
            ]
        );
        let changed: Value = serde_json::from_str(&staged[1].1).unwrap();
        assert_eq!(
            changed,
            json!({"shipment_id":1,"from":"in_warehouse","to":"assigned"})
        );
        let audit: Value = serde_json::from_str(&staged[2].1).unwrap();
        assert_eq!(audit["entity"], "shipment_assignment");
        assert_eq!(audit["after"], json!({"vehicle_id":2}).to_string());
    }
    // ...but not one that is out of service, without a driver, or too small.
    for vehicle in [4, 5, 6] {
        let (status, body) = call(
            &api,
            state,
            target,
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
        state,
        target,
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
        state,
        target,
        Some(1),
        "POST",
        &assign(4),
        Some(json!({"vehicle_id":1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &api,
        state,
        target,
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
        .execute(pool)
        .await
        .unwrap();
    let (status, body) = call(
        &api,
        state,
        target,
        Some(1),
        "POST",
        &assign(1),
        Some(json!({"vehicle_id":1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "VEHICLE_OVERLOADED");

    let audited: i64 = sqlx::query_scalar(match target {
        Target::Monolith => {
            "SELECT COUNT(*) FROM dev_audit_log WHERE entity='shipment_assignment' AND entity_id=1"
        }
        Target::Standalone => {
            "SELECT COUNT(*) FROM dev_event WHERE type='user.audit_recorded'
             AND JSON_VALUE(data,'$.entity')='shipment_assignment' AND JSON_VALUE(data,'$.entity_id')=1"
        }
    })
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // Nobody assigns drivers by hand (#526): a driver who joins with a B
    // licence gets the free van 6 on the next scan, and van 6 is offered.
    sqlx::raw_sql(
        "INSERT INTO dev_driver VALUES (7,1,1);
         INSERT INTO dev_driver_license VALUES (7,'B');",
    )
    .execute(pool)
    .await
    .unwrap();
    let (status, found) = call(
        &api,
        state,
        target,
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
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(automatic, vec![(6, 7, "confirmed".into())]);
    // The next scan finds them paired and adds nothing.
    call(
        &api,
        state,
        target,
        Some(1),
        "POST",
        scan,
        Some(json!({"qr_code":"AMS-5"})),
    )
    .await;
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_vehicle_assignment")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(rows, 6);
}

async fn call(
    api: &Router,
    state: &AppState,
    target: Target,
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
        // The monolith reads permissions from the database; the service trusts the token.
        let token = match target {
            Target::Monolith => state.jwt.issue(id, Purpose::Access).unwrap(),
            Target::Standalone => {
                let permissions = if id == 1 {
                    vec!["shipments.manage".to_owned()]
                } else {
                    Vec::new()
                };
                let grant = AccessGrant {
                    department_id: Some(10),
                    permissions,
                };
                state
                    .jwt
                    .issue_access(id, AccountKind::Employee, grant, now())
                    .unwrap()
            }
        };
        request = request.header("authorization", format!("Bearer {token}"));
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
