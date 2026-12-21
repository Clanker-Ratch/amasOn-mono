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
    events::{DomainEvent, EventEnvelope, StoredEvent},
    jwt::{AccessGrant, now},
    revocations::Revocations,
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_shipments_test"]
async fn registers_shipments_with_rate_label_and_initial_history() {
    let url = std::env::var("SHIPMENTS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_shipments_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,email VARCHAR(150),active TINYINT(1),type VARCHAR(20),department_id INT);
         INSERT INTO dev_app_user VALUES (1,'logistics@amason.test',1,'employee',10),(2,'accounting@amason.test',1,'employee',20),
           (3,'sales@amason.test',1,'employee',30),(4,'driver@amason.test',1,'employee',10),(5,'other-driver@amason.test',1,'employee',10);
         CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
         INSERT INTO dev_role VALUES (1,10),(2,20),(3,10);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY(user_id,role_id));
         INSERT INTO dev_user_role VALUES (1,1),(2,2),(4,3),(5,3);
         CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
         INSERT INTO dev_permission VALUES (1,'shipments.manage',10),(2,'shipments.view_delivery',20),(3,'routes.drive',10);
         CREATE TABLE dev_role_permission (role_id INT,permission_id INT,PRIMARY KEY(role_id,permission_id));
         INSERT INTO dev_role_permission VALUES (1,1),(2,2),(3,3);
         CREATE TABLE dev_customer (id INT PRIMARY KEY,name VARCHAR(150),active TINYINT(1));
         INSERT INTO dev_customer VALUES (7,'Amasón Test',1),(8,'Inactive',0);
         CREATE TABLE dev_rate (id INT PRIMARY KEY,type ENUM('letter','parcel'),name VARCHAR(80),max_weight_g INT,
           max_length_cm SMALLINT,max_width_cm SMALLINT,max_height_cm SMALLINT,price_cents INT,active TINYINT(1));
         INSERT INTO dev_rate VALUES (1,'parcel','Small',1000,25,15,10,290,1), (2,'parcel','Large',3000,70,50,35,590,1),
           (3,'parcel','Inactive',5000,NULL,NULL,NULL,100,0),(4,'letter','Envelope',500,NULL,NULL,NULL,120,1);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT,rate_id INT,sender_name VARCHAR(150),sender_address VARCHAR(200),recipient_name VARCHAR(150),recipient_phone VARCHAR(20),
           recipient_email VARCHAR(150),recipient_address VARCHAR(200),recipient_postal_code CHAR(5),recipient_city VARCHAR(80),
           weight_g INT,length_cm SMALLINT,width_cm SMALLINT,height_cm SMALLINT,amount_cents INT,
           order_id INT NULL,original_shipment_id INT NULL,is_return TINYINT(1) AS (original_shipment_id IS NOT NULL) VIRTUAL,pickup_point_id INT NULL,
           created_by INT,created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           user_id INT, latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,
           UNIQUE KEY (shipment_id,sequence));
         CREATE TABLE dev_route_stop (id INT PRIMARY KEY,route_id INT,stop_order SMALLINT,
           type ENUM('delivery','pickup','pickup_point'),shipment_id INT,
           status ENUM('pending','done','cancelled','failed','reassigned'),estimated_time DATETIME,pickup_point_id INT,
           actual_time DATETIME,failure_reason VARCHAR(255));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status,h.sequence AS status_sequence,h.changed_at AS status_changed_at,
           (SELECT t.estimated_time FROM dev_route_stop t WHERE t.shipment_id=s.id AND t.status<>'reassigned' ORDER BY t.id DESC LIMIT 1) AS estimated_time
           FROM dev_shipment s LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,city VARCHAR(80),name VARCHAR(150),address VARCHAR(200),
           postal_code CHAR(5),phone VARCHAR(20));
         CREATE TABLE dev_payment (id INT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NULL,amount_cents INT NOT NULL,
           method ENUM('cash','card','redsys','bank_transfer') NOT NULL,installment_number TINYINT NOT NULL DEFAULT 1,
           status ENUM('pending','collected','failed','refunded') NOT NULL DEFAULT 'pending',paid_at DATETIME NULL,
           active_key TINYINT AS (IF(status IN ('pending','collected'),1,NULL)) VIRTUAL);
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,
           data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY,number VARCHAR(20));
         CREATE TABLE dev_delivery (id INT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL UNIQUE,driver_id INT,pickup_point_id INT,
           receiver_name VARCHAR(150) NOT NULL,receiver_id_number VARCHAR(9) NOT NULL,signature_path VARCHAR(255) NOT NULL,pin_verified TINYINT(1),
           CHECK (driver_id IS NULL <> (pickup_point_id IS NULL)));
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,
           created_at DATETIME,drive_owner_id INT,trashed_at DATETIME,trashed_by INT,UNIQUE(parent_folder_id,name));
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,
           owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,trashed_at DATETIME,trashed_by INT);
         CREATE TABLE dev_driver (id INT PRIMARY KEY,user_id INT);
         INSERT INTO dev_driver VALUES (10,4),(20,5);
         CREATE TABLE dev_vehicle (id INT PRIMARY KEY,plate_number VARCHAR(10));
         INSERT INTO dev_vehicle VALUES (30,'1234LMN');
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY,driver_id INT,vehicle_id INT,assignment_date DATE,
           status ENUM('proposed','confirmed','cancelled') NOT NULL DEFAULT 'confirmed');
         INSERT INTO dev_vehicle_assignment (id,driver_id) VALUES (50,10);
         CREATE TABLE dev_route (id INT PRIMARY KEY,assignment_id INT,status ENUM('proposed','confirmed','in_progress','closed'),started_at DATETIME);
         INSERT INTO dev_route (id,assignment_id,status) VALUES (60,50,'confirmed');",
    ).execute(&pool).await.unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone())
        .with_document_root(documents_dir());
    let revocations = Revocations::default();
    let standalone =
        shipments_api::access::routes(pool.clone(), state.jwt.clone(), revocations.clone());
    let issue = |id, permissions: Vec<String>| {
        state
            .jwt
            .issue_access(
                id,
                AccountKind::Employee,
                AccessGrant {
                    department_id: Some(10),
                    permissions,
                },
                now(),
            )
            .unwrap()
    };
    let permission = issue(1, vec!["shipments.manage".into()]);
    let refused = issue(2, vec!["shipments.view_delivery".into()]);
    let path = "/api/v1/rates";
    assert_eq!(
        call_with(&standalone, None, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call_with(&standalone, Some(refused), "GET", path, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, rates) = call_with(&standalone, Some(permission.clone()), "GET", path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        rates
            .as_array()
            .unwrap()
            .iter()
            .map(|rate| rate["id"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [4, 1, 2]
    );
    revocations.apply(&EventEnvelope::new(
        DomainEvent::PermissionsChanged { user_id: 1 },
        None,
        chrono::Utc::now(),
    ));
    assert_eq!(
        call_with(&standalone, Some(permission), "GET", path, None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let mut events = state.events.subscribe();
    let api = app(state.clone());
    let shipments = "/api/v1/shipments";
    let input = json!({"type":"parcel","weight_grams":500,"length_cm":10,"width_cm":20,"height_cm":14,
        "customer_id":7,"sender_name":"Sender","sender_address":"Warehouse street","recipient_name":"<Test>",
        "recipient_address":"Test Street","recipient_postal_code":"29001","recipient_city":"Málaga",
        "recipient_email":"  fixture@amason.test  ","recipient_phone":"   5551234  "});

    let (status, _) = call(
        &api,
        &state,
        Some(2),
        "POST",
        shipments,
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, created) = call(
        &api,
        &state,
        Some(1),
        "POST",
        shipments,
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    let code = created["tracking_code"].as_str().unwrap();
    assert!(code.starts_with("AMS-") && code.len() <= 20);
    assert_eq!(created["qr_code"], code);
    assert_eq!(created["amount_cents"], 290);
    assert_eq!(created["rate"]["id"], 1);
    assert_eq!(created["customer"]["name"], "Amasón Test");
    assert_eq!(created["history"][0]["status"], "registered");
    assert_eq!(created["recipient_email"], "fixture@amason.test");
    assert_eq!(created["recipient_phone"], "5551234");
    // The separated service waits for its own directory projection instead of
    // querying the customer table or silently hiding existing parcels.
    sqlx::query("CREATE TABLE IF NOT EXISTS dev_customer_order (id INT PRIMARY KEY)")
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
    let token = issue(1, vec!["shipments.manage".into()]);
    assert_eq!(
        call_with(&standalone, Some(token.clone()), "GET", shipments, None)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    for (event_id, name) in [(2, "Amasón Test"), (1, "Stale name")] {
        shipments_api::directory::apply(
            &pool,
            StoredEvent {
                id: event_id,
                envelope: EventEnvelope::new(
                    DomainEvent::CustomerChanged {
                        customer_id: 7,
                        user_id: None,
                        name: name.into(),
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
    let (status, list) = call_with(&standalone, Some(token), "GET", shipments, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list[0]["id"], id);
    assert_eq!(list[0]["customer"]["name"], "Amasón Test");
    assert_eq!(list[0]["tracking_code"], code);
    check_standalone_detail_and_create(&pool, &state, &standalone, id, &input).await;
    let version: (i32, i32) =
        sqlx::query_as("SELECT row_version,status_sequence FROM dev_v_shipment WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(version, (0, 1));
    assert_eq!(created["history"][0]["changed_by"], "logistics@amason.test");
    assert!(
        matches!(events.recv().await.unwrap().event, DomainEvent::ShipmentRegistered { shipment_id, .. } if shipment_id == id as u64)
    );

    let (status, listed) = call(
        &api,
        &state,
        Some(1),
        "GET",
        &format!("{shipments}?status=registered"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed[0]["id"], id);
    let (status, detail) = call(
        &api,
        &state,
        Some(1),
        "GET",
        &format!("{shipments}/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let (status, label) = call(
        &api,
        &state,
        Some(1),
        "GET",
        &format!("{shipments}/{id}/label"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{label}");
    let label = label.as_str().unwrap();
    assert!(label.contains("<svg") && label.contains(code) && label.contains("&lt;Test&gt;"));
    let path = format!("{shipments}/{id}/label");
    let (status, extracted_label) = call_with(
        &standalone,
        Some(issue(1, vec!["shipments.manage".into()])),
        "GET",
        &path,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(extracted_label.as_str(), Some(label));
    assert_eq!(
        call_with(&standalone, None, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );

    let mut oversized = input.clone();
    oversized["weight_grams"] = json!(3200);
    let (status, rejected) = call(&api, &state, Some(1), "POST", shipments, Some(oversized)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(rejected["code"], "NO_APPLICABLE_RATE");
    let (_, second) = call(&api, &state, Some(1), "POST", shipments, Some(input)).await;
    assert_ne!(second["tracking_code"], code);
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_audit_log WHERE entity='shipment'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 2);

    let status_path = format!("{shipments}/{id}/status");
    let (status, error) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &status_path,
        Some(json!({"status":"delivered"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "INVALID_SHIPMENT_TRANSITION");
    assert_eq!(
        call(
            &api,
            &state,
            Some(2),
            "PATCH",
            &status_path,
            Some(json!({"status":"paid"}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, changed) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &status_path,
        Some(json!({"status":"paid","latitude":36.72,"longitude":-4.42,"comment":"  Paid  "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["history"][1]["location"], "36.720000, -4.420000");
    assert_eq!(changed["history"][1]["changed_by"], "logistics@amason.test");
    assert_eq!(changed["history"][1]["comment"], "Paid");
    let (_, same) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &status_path,
        Some(json!({"status":"paid"})),
    )
    .await;
    assert_eq!(same["history"].as_array().unwrap().len(), 2);
    let item = format!("{shipments}/{id}");
    let (status, summary) = call(&api, &state, Some(2), "GET", &item, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary, json!({"id":id,"delivered":false}));
    assert_eq!(
        call(&api, &state, Some(3), "GET", &item, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, cancelled) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &format!("{item}/cancel"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["history"].as_array().unwrap().len(), 3);
    let sequence: Vec<i32> = sqlx::query_scalar(
        "SELECT sequence FROM dev_shipment_status_history WHERE shipment_id=? ORDER BY sequence",
    )
    .bind(id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(sequence, [1, 2, 3]);

    let tracked_id = second["id"].as_i64().unwrap();
    let tracking_code = second["tracking_code"].as_str().unwrap();
    let tracked_status = format!("{shipments}/{tracked_id}/status");
    for next in ["paid", "in_warehouse", "assigned", "out_for_delivery"] {
        let (status,response) = call(&api,&state,Some(1),"PATCH",&tracked_status,
            Some(json!({"status":next,"comment":"Private phone 555555555","latitude":36.72,"longitude":-4.42}))).await;
        assert_eq!(status, StatusCode::OK, "{response}");
    }
    sqlx::query("INSERT INTO dev_route_stop (id,shipment_id,estimated_time,status) VALUES (9,?,'2026-12-16 17:00:00','pending')")
        .bind(tracked_id)
        .execute(&pool)
        .await
        .unwrap();
    let (status, public) = call(
        &api,
        &state,
        None,
        "GET",
        &format!(
            "/api/v1/public/tracking/{}",
            tracking_code.to_ascii_lowercase()
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    assert_eq!(public.as_object().unwrap().len(), 5);
    assert_eq!(public["tracking_code"], tracking_code);
    assert_eq!(public["status"], "out_for_delivery");
    assert_eq!(public["approximate_location"], "Málaga");
    assert_eq!(public["estimated_delivery"], "2026-12-16T18:00:00+01:00");
    assert_eq!(public["history"][0]["status"], "registered");
    assert_eq!(public["history"][4]["location"], "Málaga");
    for change in public["history"].as_array().unwrap() {
        assert_eq!(change.as_object().unwrap().len(), 3);
        assert!(change["at"].as_str().unwrap().contains('T'));
    }
    let encoded = public.to_string();
    for private in [
        "Test Street",
        "<Test>",
        "logistics@amason.test",
        "555555555",
        "36.72",
        "recipient_name",
        "comment",
    ] {
        assert!(!encoded.contains(private));
    }
    let (status, unknown) = call(
        &api,
        &state,
        None,
        "GET",
        "/api/v1/public/tracking/AMS-000000",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        unknown,
        json!({"code":"NOT_FOUND","message":"Shipment not found"})
    );

    let input = json!({"recipient_postal_code":"28001","recipient_city":"Madrid"});
    let (status, _) = call(
        &api,
        &state,
        Some(1),
        "POST",
        &format!("{item}/return"),
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let second_id = tracked_id;
    let (status, details) = call(
        &api,
        &state,
        Some(1),
        "PATCH",
        &tracked_status,
        Some(json!({"status":"delivered"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{details}");
    let returns = format!("{shipments}/{second_id}/return");
    let (status, returned) =
        call(&api, &state, Some(1), "POST", &returns, Some(input.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_eq!(returned["original_shipment_id"], second_id);
    assert_ne!(returned["qr_code"], second["qr_code"]);
    assert_eq!(returned["recipient_name"], "Sender");
    assert_eq!(returned["sender_address"], "Test Street");
    let (status, duplicate) = call(&api, &state, Some(1), "POST", &returns, Some(input)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(duplicate["code"], "RETURN_ALREADY_EXISTS");
    let return_id = returned["id"].as_i64().unwrap();
    sqlx::query("INSERT INTO dev_route_stop (id,route_id,stop_order,type,shipment_id,status) VALUES (1,60,1,'pickup',?,'pending')")
        .bind(return_id)
        .execute(&pool)
        .await
        .unwrap();
    let driver_route = "/api/v1/driver/returns";
    let (status, pickups) = call(&api, &state, Some(4), "GET", driver_route, None).await;
    assert_eq!(status, StatusCode::OK, "{pickups}");
    assert_eq!(pickups[0]["id"], return_id);
    assert_eq!(pickups[0]["pickup_address"], "Test Street");
    let (_, pickups) = call(&api, &state, Some(5), "GET", driver_route, None).await;
    assert_eq!(pickups, json!([]));
    check_standalone_status_and_returns(&pool, &state, &standalone, second_id, return_id).await;

    driver_checks_the_load_and_starts_the_route(&api, &state).await;
    driver_closes_the_stops_in_order(&api, &state).await;
    lists_prepaid_shipments_awaiting_drop_off(&api, &state).await;
    pickup_point_hands_over_its_parcels(&api, &state).await;
}

/// Prepaid shipments (ENV-06): 910 is paid and waits for the drop-off at its
/// pickup point, 911 is still waiting for the payment and 912 is paid but has
/// no pickup point. Uses its own ids, apart from the shipments above.
async fn lists_prepaid_shipments_awaiting_drop_off(api: &Router, state: &AppState) {
    sqlx::raw_sql(
        "INSERT INTO dev_pickup_point VALUES (910,'Málaga','Kiosk Centro','Calle Larios 1','29005','952000910');
         INSERT INTO dev_shipment (id,tracking_code,qr_code,customer_id,rate_id,recipient_name,recipient_city,
             pickup_point_id,created_at) VALUES
           (910,'P-910','QR-910',7,1,'Marta','Málaga',910,'2026-12-15 09:00:00'),
           (911,'P-911','QR-911',7,1,'Pedro','Málaga',910,'2026-12-15 10:00:00'),
           (912,'P-912','QR-912',7,1,'Rosa','Málaga',NULL,'2026-12-15 11:00:00');
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (910,1,'registered','2026-12-15 09:00:00'),(910,2,'paid','2026-12-15 09:03:00'),
           (911,1,'registered','2026-12-15 10:00:00'),
           (912,1,'registered','2026-12-15 11:00:00'),(912,2,'paid','2026-12-15 11:01:00');
         INSERT INTO dev_payment (shipment_id,amount_cents,method,status,paid_at) VALUES
           (910,290,'redsys','collected','2026-12-15 09:03:00'),(910,290,'redsys','failed',NULL),
           (911,290,'redsys','pending',NULL);",
    )
    .execute(&state.database)
    .await
    .unwrap();
    let shipments = "/api/v1/shipments";
    let list = |status: &str| format!("{shipments}?status={status}");
    let item = |id: i32| format!("{shipments}/{id}");

    let (status, awaiting) =
        call(api, state, Some(1), "GET", &list("awaiting_drop_off"), None).await;
    assert_eq!(status, StatusCode::OK, "{awaiting}");
    let ids: Vec<i64> = awaiting
        .as_array()
        .unwrap()
        .iter()
        .map(|shipment| shipment["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [910]);
    assert_eq!(awaiting[0]["status"], "paid");
    let (status, paid) = call(api, state, Some(1), "GET", &list("paid"), None).await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    assert_eq!(paid.as_array().unwrap().len(), 2);
    let (status, _) = call(api, state, Some(1), "GET", &list("lost"), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, detail) = call(api, state, Some(1), "GET", &item(910), None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(
        detail["pickup_point"],
        json!({"id":910,"name":"Kiosk Centro","address":"Calle Larios 1","postal_code":"29005","city":"Málaga"})
    );
    // The collected payment wins over the newer failed attempt.
    assert_eq!(
        detail["payment"],
        json!({"status":"collected","method":"redsys","paid_at":"2026-12-15T10:03:00+01:00"})
    );
    let (_, pending) = call(api, state, Some(1), "GET", &item(911), None).await;
    assert_eq!(
        pending["payment"],
        json!({"status":"pending","method":"redsys","paid_at":null})
    );
    let (_, plain) = call(api, state, Some(1), "GET", &item(912), None).await;
    assert_eq!(plain["pickup_point"], Value::Null);
    assert_eq!(plain["payment"], Value::Null);
}

/// The driver 5 has a route for today (APP-02) with four parcels to load and a
/// return to collect. Uses its own ids, apart from the shipments created above.
async fn driver_checks_the_load_and_starts_the_route(api: &Router, state: &AppState) {
    let pool = &state.database;
    let today = domain::time::madrid_date(&chrono::Utc::now()).to_string();
    sqlx::raw_sql(&format!(
        "INSERT INTO dev_vehicle_assignment (id,driver_id,vehicle_id,assignment_date) VALUES
           (500,20,30,'{today}' - INTERVAL 1 DAY),(501,20,30,'{today}');
         INSERT INTO dev_route (id,assignment_id,status) VALUES (600,500,'confirmed'),(601,501,'proposed');
         INSERT INTO dev_pickup_point VALUES (900,'Málaga','Corner shop','Shop Street 1','29003','952000000');
         INSERT INTO dev_shipment (id,tracking_code,qr_code,sender_name,sender_address,recipient_name,recipient_phone,
             recipient_address,recipient_postal_code,recipient_city,original_shipment_id) VALUES
           (701,'R-701','QR-701','Sender','Warehouse','Ana','600000701','First Street','29001','Málaga',NULL),
           (702,'R-702','QR-702','Sender','Warehouse','Luis',NULL,'Second Street','29002','Málaga',NULL),
           (703,'R-703','QR-703','Sender','Warehouse','Eva',NULL,'Third Street','29004','Málaga',NULL),
           (704,'R-704','QR-704','Sender','Warehouse','Old owner','600000704','Return Street','29005','Málaga',NULL),
           (705,'R-705','QR-705','Old owner','Return Street','Sender',NULL,'Warehouse','29010','Málaga',704),
           (706,'R-706','QR-706','Sender','Warehouse','Moved',NULL,'Other Street','29006','Málaga',NULL);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (701,1,'assigned',UTC_TIMESTAMP()),(702,1,'in_warehouse',UTC_TIMESTAMP()),(703,1,'cancelled',UTC_TIMESTAMP()),
           (704,1,'delivered',UTC_TIMESTAMP()),(705,1,'registered',UTC_TIMESTAMP()),(706,1,'assigned',UTC_TIMESTAMP());
         INSERT INTO dev_route_stop (id,route_id,stop_order,type,shipment_id,status,estimated_time,pickup_point_id) VALUES
           (801,601,2,'delivery',701,'pending','2026-12-16 09:15:00',NULL),
           (802,601,1,'pickup_point',702,'pending',NULL,900),
           (803,601,3,'delivery',703,'pending',NULL,NULL),
           (804,601,4,'pickup',705,'pending',NULL,NULL),
           (805,601,5,'delivery',706,'reassigned',NULL,NULL);"
    ))
    .execute(pool)
    .await
    .unwrap();
    let path = "/api/v1/driver/todays-route";
    let start = "/api/v1/driver/todays-route/start";
    let load = |codes: &[&str]| Some(json!({ "scanned": codes }));

    // Yesterday's route is not today's, and today's is not confirmed yet.
    let (status, route) = call(api, state, Some(5), "GET", path, None).await;
    assert_eq!((status, route), (StatusCode::OK, Value::Null));
    let (status, _) = call(api, state, Some(5), "POST", start, load(&[])).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    sqlx::query("UPDATE dev_route SET status='confirmed' WHERE id=601")
        .execute(pool)
        .await
        .unwrap();
    let (status, route) = call(api, state, Some(5), "GET", path, None).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(route["id"], 601);
    assert_eq!(route["status"], "confirmed");
    assert_eq!(route["vehicle"], "1234LMN");
    assert_eq!(
        route["stops"],
        json!([
            {"id":802,"order":1,"type":"pickup_point","status":"pending","name":"Corner shop",
             "address":"Shop Street 1","postal_code":"29003","city":"Málaga","phone":"952000000",
             "qr_code":"QR-702","estimated_time":null},
            {"id":801,"order":2,"type":"delivery","status":"pending","name":"Ana",
             "address":"First Street","postal_code":"29001","city":"Málaga","phone":"600000701",
             "qr_code":"QR-701","estimated_time":"2026-12-16T10:15:00+01:00"},
            {"id":804,"order":4,"type":"pickup","status":"pending","name":"Old owner",
             "address":"Return Street","postal_code":"29005","city":"Málaga","phone":"600000704",
             "qr_code":"QR-705","estimated_time":null}
        ])
    );

    // Only a driver, and only their own route.
    let (status, _) = call(api, state, Some(1), "GET", path, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(api, state, Some(1), "POST", start, load(&[])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, other) = call(api, state, Some(4), "GET", path, None).await;
    assert_eq!(other, Value::Null);

    // A missing parcel, one of another route, and a return still at the customer's.
    for codes in [
        &["QR-701"][..],
        &["QR-701", "QR-702", "QR-706"],
        &["QR-701", "QR-702", "QR-705"],
    ] {
        let (status, error) = call(api, state, Some(5), "POST", start, load(codes)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["code"], "LOAD_MISMATCH");
    }
    let (status, _) = call(api, state, Some(5), "POST", start, Some(json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // One parcel was never assigned: nothing changes, not even the others.
    let complete = ["QR-701", "QR-702", "QR-702"];
    let (status, error) = call(api, state, Some(5), "POST", start, load(&complete)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "INVALID_SHIPMENT_TRANSITION");
    assert_eq!(status_of(state, 701).await, "assigned");
    let (_, route) = call(api, state, Some(5), "GET", path, None).await;
    assert_eq!(route["status"], "confirmed");

    sqlx::query("UPDATE dev_shipment_status_history SET status='assigned' WHERE shipment_id=702")
        .execute(pool)
        .await
        .unwrap();
    let mut events = state.events.subscribe();
    let (status, route) = call(api, state, Some(5), "POST", start, load(&complete)).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(route["status"], "in_progress");
    assert_eq!(status_of(state, 701).await, "out_for_delivery");
    assert_eq!(status_of(state, 702).await, "out_for_delivery");
    assert_eq!(status_of(state, 705).await, "registered");
    for id in [701, 702] {
        assert!(matches!(
            &events.recv().await.unwrap().event,
            DomainEvent::ShipmentStatusChanged { shipment_id, from, to }
                if *shipment_id == id && from == "assigned" && to == "out_for_delivery"
        ));
    }

    // A retry after a lost answer changes nothing.
    let (status, again) = call(api, state, Some(5), "POST", start, load(&[])).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, route);
    let (started, entries): (bool, i64) = sqlx::query_as(
        "SELECT started_at IS NOT NULL,(SELECT COUNT(*) FROM dev_audit_log WHERE entity='route' AND entity_id=601)
         FROM dev_route WHERE id=601",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((started, entries), (true, 1));
}

/// Goes on with the route that was started above: a pickup point, a delivery
/// and a return.
async fn driver_closes_the_stops_in_order(api: &Router, state: &AppState) {
    let pool = &state.database;
    let close = |stop: i32| format!("/api/v1/driver/todays-route/stops/{stop}/close");
    let done = |code: &str| Some(json!({"result":"done","qr_code":code}));
    let signed =
        |code: &str| Some(json!({"result":"done","qr_code":code,"receipt":receipt("12345678Z")}));
    let failed = |reason: &str| Some(json!({"result":"failed","reason":reason}));

    for body in [
        json!({}),
        json!({"result":"done","qr_code":"QR-702","extra":1}),
        json!({"result":"failed"}),
        json!({"result":"failed","reason":"too far"}),
    ] {
        let (status, error) = call(api, state, Some(5), "POST", &close(802), Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    }
    let (status, _) = call(api, state, Some(1), "POST", &close(802), done("QR-702")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Another driver without a route today, and a stop that left the route.
    let (status, _) = call(api, state, Some(4), "POST", &close(802), done("QR-702")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(api, state, Some(5), "POST", &close(805), done("QR-706")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A later stop, not even to say that nobody was there, and a wrong parcel.
    for body in [done("QR-701"), failed("absent")] {
        let (status, error) = call(api, state, Some(5), "POST", &close(801), body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["code"], "STOP_NOT_CURRENT");
    }
    for body in [done("QR-701"), Some(json!({"result":"done"}))] {
        let (status, error) = call(api, state, Some(5), "POST", &close(802), body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["code"], "PARCEL_MISMATCH");
    }
    assert_eq!(status_of(state, 702).await, "out_for_delivery");

    // Nothing can be closed before the route starts.
    let set_route = "UPDATE dev_route SET status=? WHERE id=601";
    sqlx::query(set_route)
        .bind("confirmed")
        .execute(pool)
        .await
        .unwrap();
    let (status, error) = call(api, state, Some(5), "POST", &close(802), done("QR-702")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "STOP_NOT_CURRENT");
    sqlx::query(set_route)
        .bind("in_progress")
        .execute(pool)
        .await
        .unwrap();

    // A pickup point receives the parcel for the customer: nobody signs.
    let (status, error) = call(api, state, Some(5), "POST", &close(802), signed("QR-702")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");

    let mut events = state.events.subscribe();
    let (status, route) = call(api, state, Some(5), "POST", &close(802), done("QR-702")).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(route["stops"][0]["status"], "done");
    assert_eq!(status_of(state, 702).await, "at_pickup_point");
    // A retry after a lost answer changes nothing, but the result is final.
    let (status, again) = call(api, state, Some(5), "POST", &close(802), done("QR-702")).await;
    assert_eq!((status, again), (StatusCode::OK, route));
    let (status, error) = call(api, state, Some(5), "POST", &close(802), failed("absent")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");

    // Nobody was there: the parcel is still in the vehicle and the route goes on.
    let (status, route) = call(api, state, Some(5), "POST", &close(801), failed("absent")).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(route["stops"][1]["status"], "failed");
    assert_eq!(status_of(state, 701).await, "out_for_delivery");

    // The same stop again, this time delivered.
    sqlx::query("UPDATE dev_route_stop SET status='pending',failure_reason=NULL WHERE id=801")
        .execute(pool)
        .await
        .unwrap();
    // The customer must show a valid DNI or NIE and sign (APP-03).
    let (status, error) = call(api, state, Some(5), "POST", &close(801), done("QR-701")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    let wrong_id = json!({"result":"done","qr_code":"QR-701","receipt":receipt("12345678A")});
    let (status, error) = call(api, state, Some(5), "POST", &close(801), Some(wrong_id)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["code"], "INVALID_ID_NUMBER");
    let mut unsigned = receipt("12345678Z");
    unsigned["signature"] = json!("data:image/png;base64,AAAA");
    let unsigned = json!({"result":"done","qr_code":"QR-701","receipt":unsigned});
    let (status, error) = call(api, state, Some(5), "POST", &close(801), Some(unsigned)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(status_of(state, 701).await, "out_for_delivery");

    let (status, route) = call(api, state, Some(5), "POST", &close(801), signed("QR-701")).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(status_of(state, 701).await, "delivered");
    assert_signed_delivery(state, 701, "R-701", "driver_id=20").await;

    // A collected return changes when the warehouse receives it, not before.
    let (status, route) = call(api, state, Some(5), "POST", &close(804), done("QR-705")).await;
    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(route["status"], "in_progress");
    assert_eq!(status_of(state, 705).await, "registered");
    for (id, status) in [(702, "at_pickup_point"), (701, "delivered")] {
        assert!(matches!(
            &events.recv().await.unwrap().event,
            DomainEvent::ShipmentStatusChanged { shipment_id, from, to }
                if *shipment_id == id && from == "out_for_delivery" && to == status
        ));
    }

    let audited: Vec<(i64, String)> = sqlx::query_as(
        "SELECT entity_id,data_after FROM dev_audit_log WHERE entity='route_stop' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let audited: Vec<(i64, Value)> = audited
        .into_iter()
        .map(|(id, after)| (id, serde_json::from_str(&after).unwrap()))
        .collect();
    let closed = |status: &str, reason: Value| json!({"status":status,"failure_reason":reason});
    assert_eq!(
        audited,
        [
            (802, closed("done", Value::Null)),
            (801, closed("failed", json!("Nobody was there"))),
            (801, closed("done", Value::Null)),
            (804, closed("done", Value::Null)),
        ]
    );
    let untimed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_route_stop WHERE id IN (801,802,804) AND actual_time IS NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(untimed, 0);
}

/// The pickup point view (PTO-01). The user 6 runs the point 900, where the
/// driver left 702 above (routing takes the stop's point from the shipment); the user 7 runs a point that is no longer active.
/// 720 waits at another point and 721 is a prepaid parcel not dropped off yet.
async fn pickup_point_hands_over_its_parcels(api: &Router, state: &AppState) {
    let pool = &state.database;
    sqlx::raw_sql(
        "ALTER TABLE dev_pickup_point ADD COLUMN user_id INT NULL,ADD COLUMN collaborator_id INT NULL,
           ADD COLUMN active TINYINT(1) NOT NULL DEFAULT 1;
         CREATE TABLE dev_v_collaborator (id INT PRIMARY KEY,user_id INT,active TINYINT(1),is_pickup_point INT);
         INSERT INTO dev_app_user VALUES (6,'point@amason.test',1,'employee',10),(7,'closed@amason.test',1,'employee',10);
         UPDATE dev_pickup_point SET user_id=6 WHERE id=900;
         UPDATE dev_shipment SET pickup_point_id=900 WHERE id=702;
         INSERT INTO dev_pickup_point (id,city,name,address,postal_code,phone,user_id,active)
           VALUES (901,'Málaga','Closed shop','Shop Street 2','29003',NULL,7,0);
         INSERT INTO dev_shipment (id,tracking_code,qr_code,recipient_name,pickup_point_id) VALUES
           (720,'R-720','QR-720','Other',910),(721,'R-721','QR-721','Prepaid',900);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (720,1,'at_pickup_point',UTC_TIMESTAMP()),(721,1,'registered',UTC_TIMESTAMP()),(721,2,'paid',UTC_TIMESTAMP());",
    )
    .execute(pool)
    .await
    .unwrap();
    let parcels = "/api/v1/pickup-point/parcels";
    let handover = "/api/v1/pickup-point/handover";
    let scan = |code: &str| Some(json!({ "qr_code": code, "receipt": receipt("X1234567L") }));

    // Only the user of an active point, and no customer.
    for user in [1, 7] {
        let (status, _) = call(api, state, Some(user), "GET", parcels, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(api, state, Some(user), "POST", handover, scan("QR-702")).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = call(api, state, None, "GET", parcels, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, listed) = call(api, state, Some(6), "GET", parcels, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], 702);
    assert_eq!(listed[0]["tracking_code"], "R-702");
    assert_eq!(listed[0]["qr_code"], "QR-702");
    assert_eq!(listed[0]["recipient_name"], "Luis");
    assert_eq!(listed[0]["recipient_phone"], Value::Null);
    assert!(listed[0]["arrived_at"].as_str().unwrap().ends_with(":00"));

    for body in [
        json!({}),
        json!({"qr_code":"  "}),
        json!({"qr_code":"QR-702","x":1}),
        // Handing a parcel over needs the receiver's ID and signature.
        json!({"qr_code":"QR-702"}),
        json!({"qr_code":"QR-702","receipt":{"id_number":"X1234567L"}}),
    ] {
        let (status, error) = call(api, state, Some(6), "POST", handover, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    }
    // Another point's parcel looks like an unknown one.
    for code in ["QR-720", "QR-none"] {
        let (status, _) = call(api, state, Some(6), "POST", handover, scan(code)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(status_of(state, 720).await, "at_pickup_point");
    // A prepaid parcel still to be dropped off cannot be handed over.
    let (status, error) = call(api, state, Some(6), "POST", handover, scan("QR-721")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "INVALID_SHIPMENT_TRANSITION");

    let wrong_id = json!({"qr_code":"QR-702","receipt":receipt("X1234567A")});
    let (status, error) = call(api, state, Some(6), "POST", handover, Some(wrong_id)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(status_of(state, 702).await, "at_pickup_point");

    let mut events = state.events.subscribe();
    let (status, done) = call(api, state, Some(6), "POST", handover, scan(" QR-702 ")).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        done,
        json!({"id":702,"tracking_code":"R-702","status":"delivered"})
    );
    assert_eq!(status_of(state, 702).await, "delivered");
    assert!(matches!(
        &events.recv().await.unwrap().event,
        DomainEvent::ShipmentStatusChanged { shipment_id, from, to }
            if *shipment_id == 702 && from == "at_pickup_point" && to == "delivered"
    ));
    // A retry after a lost answer changes nothing.
    let (status, again) = call(api, state, Some(6), "POST", handover, scan("QR-702")).await;
    assert_eq!((status, again), (StatusCode::OK, done));
    assert_signed_delivery(state, 702, "R-702", "pickup_point_id=900").await;
    let (status, listed) = call(api, state, Some(6), "GET", parcels, None).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));

    let history: Vec<(Option<i32>, String)> = sqlx::query_as(
        "SELECT user_id,CAST(status AS CHAR) FROM dev_shipment_status_history
         WHERE shipment_id=702 AND status='delivered'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(history, [(Some(6), "delivered".to_owned())]);
    let audited: Vec<(i32, String)> = sqlx::query_as(
        "SELECT user_id,data_after FROM dev_audit_log WHERE entity='shipment' AND entity_id=702
         AND data_after LIKE '%delivered%'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(audited.len(), 1);
    assert_eq!(audited[0].0, 6);

    pickup_point_collaborator_hands_over(api, state).await;
    driver_collaborator_runs_its_route(api, state).await;
    standalone_driver_and_pickup_point(state).await;
}

/// The driver app and the pickup point view served by shipments-api: the
/// handover is recorded there and management writes the signed delivery
/// note from `delivery.signed`. Uses its own ids, after everything above.
async fn standalone_driver_and_pickup_point(state: &AppState) {
    let pool = &state.database;
    let standalone =
        shipments_api::access::routes(pool.clone(), state.jwt.clone(), Revocations::default());
    let today = domain::time::madrid_date(&chrono::Utc::now()).to_string();
    sqlx::raw_sql(&format!(
        "DELETE FROM dev_event;
         INSERT INTO dev_shipment_user (user_id,name,email,active,event_id) VALUES
           (4,'Driver','driver@amason.test',1,1),(6,'Point','point@amason.test',1,1),
           (8,'Shop','shop@amason.test',1,1),(10,'Outside','outside-driver@amason.test',1,1),
           (11,'No driver','no-driver@amason.test',1,1);
         INSERT INTO dev_shipment_collaborator (collaborator_id,user_id,active,driver,pickup_point,event_id) VALUES
           (30,8,1,0,1,1),(40,10,1,1,0,1),(41,11,1,0,0,1);
         INSERT INTO dev_vehicle_assignment (id,driver_id,vehicle_id,assignment_date) VALUES (1500,10,30,'{today}');
         INSERT INTO dev_route (id,assignment_id,status) VALUES (1600,1500,'confirmed');
         INSERT INTO dev_shipment (id,tracking_code,qr_code,sender_name,sender_address,recipient_name,
             recipient_address,recipient_postal_code,recipient_city,pickup_point_id) VALUES
           (1701,'R-1701','QR-1701','Sender','Warehouse','Marta','Seventh Street','29001','Málaga',NULL),
           (1702,'R-1702','QR-1702','Sender','Warehouse','Pablo','Eighth Street','29002','Málaga',900),
           (1703,'R-1703','QR-1703','Sender','Warehouse','Inés','Ninth Street','29004','Málaga',902);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (1701,1,'assigned',UTC_TIMESTAMP()),(1702,1,'assigned',UTC_TIMESTAMP()),
           (1703,1,'at_pickup_point',UTC_TIMESTAMP());
         INSERT INTO dev_route_stop (id,route_id,stop_order,type,shipment_id,status,estimated_time,pickup_point_id) VALUES
           (1801,1600,1,'pickup_point',1702,'pending',NULL,900),
           (1802,1600,2,'delivery',1701,'pending',NULL,NULL);"
    ))
    .execute(pool)
    .await
    .unwrap();
    let driver = Some(employee_token(pool, state, 4).await);
    let collaborator = |user| {
        Some(
            state
                .jwt
                .issue_for(user, Purpose::Access, AccountKind::Collaborator)
                .unwrap(),
        )
    };
    let route = "/api/v1/driver/todays-route";
    let start = format!("{route}/start");
    let close = |stop: i32| format!("{route}/stops/{stop}/close");

    // Only drivers: an employee without routes.drive and collaborators that
    // are not drivers get 403.
    for token in [
        Some(employee_token(pool, state, 1).await),
        collaborator(8),
        collaborator(11),
    ] {
        assert_eq!(
            call_with(&standalone, token, "GET", route, None).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let (status, mine) = call_with(&standalone, driver.clone(), "GET", route, None).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_eq!(mine["id"], 1600);
    assert_eq!(mine["vehicle"], "1234LMN");
    assert_eq!(mine["stops"][0]["name"], "Corner shop");
    assert_eq!(mine["stops"][1]["qr_code"], "QR-1701");
    let (status, other) = call_with(&standalone, collaborator(10), "GET", route, None).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    assert_eq!(other["id"], 620);

    let (status, error) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &start,
        Some(json!({"scanned":["QR-1701"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "LOAD_MISMATCH");
    let (status, started) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &start,
        Some(json!({"scanned":["QR-1701","QR-1702"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["status"], "in_progress");
    assert_eq!(status_of(state, 1701).await, "out_for_delivery");

    let done = |code: &str| Some(json!({"result":"done","qr_code":code}));
    let (status, error) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &close(1802),
        done("QR-1701"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "STOP_NOT_CURRENT");
    let (status, _) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &close(1801),
        done("QR-1702"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(status_of(state, 1702).await, "at_pickup_point");
    // A delivery needs a valid DNI or NIE and a signature.
    let (status, _) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &close(1802),
        done("QR-1701"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let wrong = json!({"result":"done","qr_code":"QR-1701","receipt":receipt("12345678A")});
    let (status, error) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &close(1802),
        Some(wrong),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "INVALID_ID_NUMBER");
    let signed = json!({"result":"done","qr_code":"QR-1701","receipt":receipt("12345678Z")});
    let (status, closed) = call_with(
        &standalone,
        driver.clone(),
        "POST",
        &close(1802),
        Some(signed.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(status_of(state, 1701).await, "delivered");
    // A retry after a lost answer changes nothing.
    let (_, again) = call_with(&standalone, driver, "POST", &close(1802), Some(signed)).await;
    assert_eq!(again, closed);

    // The pickup point hands 1702 over; the collaborator shop hands 1703 over.
    let handover = "/api/v1/pickup-point/handover";
    let scan = |code: &str| Some(json!({ "qr_code": code, "receipt": receipt("X1234567L") }));
    let point = Some(employee_token(pool, state, 6).await);
    let (status, listed) = call_with(
        &standalone,
        point.clone(),
        "GET",
        "/api/v1/pickup-point/parcels",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed[0]["id"], 1702);
    assert_eq!(
        call_with(
            &standalone,
            collaborator(11),
            "POST",
            handover,
            scan("QR-1702")
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, done) = call_with(&standalone, point, "POST", handover, scan("QR-1702")).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        done,
        json!({"id":1702,"tracking_code":"R-1702","status":"delivered"})
    );
    let (status, _) = call_with(
        &standalone,
        collaborator(8),
        "POST",
        handover,
        scan("QR-1702"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call_with(
        &standalone,
        collaborator(8),
        "POST",
        handover,
        scan("QR-1703"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Each handover staged its audit entry and one delivery.signed event,
    // which management turns into the signed delivery note, once.
    let staged: Vec<(String, String)> = sqlx::query_as(
        "SELECT type,CAST(data AS CHAR) FROM dev_event WHERE source='shipments-api'
         AND type='delivery.signed' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(staged.len(), 3);
    for (index, (kind, data)) in staged.iter().enumerate() {
        let event: DomainEvent = serde_json::from_value(
            json!({"type":kind,"data":serde_json::from_str::<Value>(data).unwrap()}),
        )
        .unwrap();
        for _ in 0..2 {
            let stored = StoredEvent {
                id: index as u64 + 1,
                envelope: EventEnvelope::new(event.clone(), None, chrono::Utc::now()),
            };
            api::write_signed_delivery_note(state, stored)
                .await
                .unwrap();
        }
    }
    let audits: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_event WHERE type='user.audit_recorded' AND JSON_VALUE(data,'$.entity')='delivery'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audits, 3);
    for (shipment, tracking, by) in [
        (1701, "R-1701", "driver_id=10"),
        (1702, "R-1702", "pickup_point_id=900"),
        (1703, "R-1703", "pickup_point_id=902"),
    ] {
        assert_signed_note(state, shipment, tracking, by).await;
    }
}

/// The `delivery` row and the delivery note written from `delivery.signed`.
async fn assert_signed_note(state: &AppState, shipment_id: i32, tracking: &str, by: &str) {
    let pool = &state.database;
    let (count, matches, path): (i64, i64, String) = sqlx::query_as(&format!(
        "SELECT COUNT(*),CAST(SUM({by}) AS SIGNED),MAX(signature_path) FROM dev_delivery WHERE shipment_id=?"
    ))
    .bind(shipment_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((count, matches), (1, 1), "delivery of {shipment_id}");
    let keys: Vec<String> = sqlx::query_scalar(
        "SELECT d.file_path FROM dev_document d JOIN dev_folder f ON f.id=d.folder_id
         WHERE f.name='Delivery notes' AND f.parent_folder_id IS NULL AND d.name=? AND d.active=1",
    )
    .bind(format!("Delivery note {tracking}.pdf"))
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(keys.len(), 1, "note of {tracking}");
    let pdf = std::fs::read(documents_dir().join(&keys[0])).unwrap();
    assert!(pdf.windows(10).any(|w| w == b"/DCTDecode"));
    let signature = std::fs::read(documents_dir().join(path)).unwrap();
    assert!(signature.starts_with(&[0xFF, 0xD8]));
}

/// A collaborator approved as a pickup point (user 8) works at its own points;
/// one whose application is not approved (user 9) gets 403.
async fn pickup_point_collaborator_hands_over(api: &Router, state: &AppState) {
    let pool = &state.database;
    sqlx::raw_sql(
        "INSERT INTO dev_app_user VALUES (8,'shop@amason.test',1,'collaborator',NULL),
           (9,'pending@amason.test',1,'collaborator',NULL);
         INSERT INTO dev_v_collaborator VALUES (30,8,1,1),(31,9,1,0);
         INSERT INTO dev_pickup_point (id,city,name,address,postal_code,phone,collaborator_id,active) VALUES
           (902,'Málaga','Partner shop','Shop Street 3','29004',NULL,30,1),
           (903,'Málaga','Pending shop','Shop Street 4','29005',NULL,31,1);
         INSERT INTO dev_shipment (id,tracking_code,qr_code,recipient_name,recipient_address,recipient_postal_code,
             recipient_city,pickup_point_id) VALUES
           (722,'R-722','QR-722','Ana','Fifth Street','29001','Málaga',902),
           (723,'R-723','QR-723','Eva','Sixth Street','29001','Málaga',903);
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (722,1,'at_pickup_point',UTC_TIMESTAMP()),(723,1,'at_pickup_point',UTC_TIMESTAMP());",
    )
    .execute(pool)
    .await
    .unwrap();
    let parcels = "/api/v1/pickup-point/parcels";
    let handover = "/api/v1/pickup-point/handover";
    let token = |user| {
        state
            .jwt
            .issue_for(user, Purpose::Access, AccountKind::Collaborator)
            .unwrap()
    };

    let scan = |code: &str| Some(json!({ "qr_code": code, "receipt": receipt("12345678Z") }));
    let (status, _) = call_with(api, Some(token(9)), "GET", parcels, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call_with(api, Some(token(9)), "POST", handover, scan("QR-723")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(status_of(state, 723).await, "at_pickup_point");

    let (status, listed) = call_with(api, Some(token(8)), "GET", parcels, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], 722);
    // Another point's parcel looks like an unknown one.
    let (status, _) = call_with(api, Some(token(8)), "POST", handover, scan("QR-723")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, done) = call_with(api, Some(token(8)), "POST", handover, scan("QR-722")).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(status_of(state, 722).await, "delivered");
    assert_signed_delivery(state, 722, "R-722", "pickup_point_id=902").await;
}

/// A collaborator approved as a driver (user 10) works its own route like an
/// employee driver; one approved only as a pickup point (user 8) and one with
/// no driver application (user 11) get 403.
async fn driver_collaborator_runs_its_route(api: &Router, state: &AppState) {
    let pool = &state.database;
    let today = domain::time::madrid_date(&chrono::Utc::now()).to_string();
    sqlx::raw_sql(&format!(
        "ALTER TABLE dev_v_collaborator ADD COLUMN is_driver INT NOT NULL DEFAULT 0;
         INSERT INTO dev_app_user VALUES (10,'outside-driver@amason.test',1,'collaborator',NULL),
           (11,'no-driver@amason.test',1,'collaborator',NULL);
         INSERT INTO dev_v_collaborator (id,user_id,active,is_pickup_point,is_driver) VALUES (40,10,1,0,1),(41,11,1,0,0);
         INSERT INTO dev_driver VALUES (30,10);
         INSERT INTO dev_vehicle_assignment (id,driver_id,vehicle_id,assignment_date) VALUES (520,30,30,'{today}');
         INSERT INTO dev_route (id,assignment_id,status) VALUES (620,520,'confirmed');
         INSERT INTO dev_shipment (id,tracking_code,qr_code,sender_name,sender_address,recipient_name,
             recipient_address,recipient_postal_code,recipient_city) VALUES
           (730,'R-730','QR-730','Sender','Warehouse','Ana','Fourth Street','29001','Málaga');
         INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at) VALUES
           (730,1,'assigned',UTC_TIMESTAMP());
         INSERT INTO dev_route_stop (id,route_id,stop_order,type,shipment_id,status,estimated_time,pickup_point_id) VALUES
           (830,620,1,'delivery',730,'pending',NULL,NULL);"
    ))
    .execute(pool)
    .await
    .unwrap();
    let token = |user| {
        state
            .jwt
            .issue_for(user, Purpose::Access, AccountKind::Collaborator)
            .unwrap()
    };
    let route = "/api/v1/driver/todays-route";
    let start = format!("{route}/start");
    let close = format!("{route}/stops/830/close");
    let returns = "/api/v1/driver/returns";

    for user in [8, 11] {
        for (method, path, body) in [
            ("GET", route, None),
            ("POST", start.as_str(), Some(json!({"scanned":[]}))),
            ("GET", returns, None),
        ] {
            let (status, _) = call_with(api, Some(token(user)), method, path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} as {user}");
        }
    }
    let (status, _) = call_with(api, None, "GET", route, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, mine) = call_with(api, Some(token(10)), "GET", route, None).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_eq!(mine["id"], 620);
    let (status, pickups) = call_with(api, Some(token(10)), "GET", returns, None).await;
    assert_eq!(status, StatusCode::OK, "{pickups}");
    assert_eq!(pickups, json!([]));
    let (status, error) = call_with(
        api,
        Some(token(10)),
        "POST",
        &start,
        Some(json!({"scanned":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    let (status, started) = call_with(
        api,
        Some(token(10)),
        "POST",
        &start,
        Some(json!({"scanned":["QR-730"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(status_of(state, 730).await, "out_for_delivery");
    let done = Some(json!({"result":"done","qr_code":"QR-730","receipt":receipt("12345678Z")}));
    let (status, closed) = call_with(api, Some(token(10)), "POST", &close, done).await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(status_of(state, 730).await, "delivered");
    assert_signed_delivery(state, 730, "R-730", "driver_id=30").await;
}

/// Where this run keeps the documents it writes.
fn documents_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("amason-shipments-{}", std::process::id()))
}

/// What the signature box of the driver app sends: a JPEG frame header of
/// 600 x 240 pixels is enough for the API.
fn receipt(id_number: &str) -> Value {
    use base64::Engine;
    let mut jpeg = vec![
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0xF0, 0x02, 0x58,
    ];
    jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
    let data = base64::engine::general_purpose::STANDARD.encode(jpeg);
    json!({"id_number": id_number, "signature": format!("data:image/jpeg;base64,{data}")})
}

/// The shipment has one `delivery` row, handed over by `by` (a driver or a
/// pickup point), and a delivery note with the signature in Documents.
async fn assert_signed_delivery(state: &AppState, shipment_id: i32, tracking: &str, by: &str) {
    let pool = &state.database;
    let (count, matches, path): (i64, i64, String) = sqlx::query_as(&format!(
        "SELECT COUNT(*),CAST(SUM({by}) AS SIGNED),MAX(signature_path) FROM dev_delivery WHERE shipment_id=?"
    ))
    .bind(shipment_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((count, matches), (1, 1), "delivery of {shipment_id}");
    let name: String =
        sqlx::query_scalar("SELECT receiver_name FROM dev_delivery WHERE shipment_id=?")
            .bind(shipment_id)
            .fetch_one(pool)
            .await
            .unwrap();
    let recipient: String =
        sqlx::query_scalar("SELECT recipient_name FROM dev_shipment WHERE id=?")
            .bind(shipment_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(name, recipient);
    let key: String = sqlx::query_scalar(
        "SELECT d.file_path FROM dev_document d JOIN dev_folder f ON f.id=d.folder_id
         WHERE f.name='Delivery notes' AND f.parent_folder_id IS NULL AND d.name=? AND d.active=1",
    )
    .bind(format!("Delivery note {tracking}.pdf"))
    .fetch_one(pool)
    .await
    .unwrap();
    let pdf = std::fs::read(documents_dir().join(key)).unwrap();
    assert!(pdf.windows(10).any(|w| w == b"/DCTDecode"));
    let signature = std::fs::read(documents_dir().join(path)).unwrap();
    assert!(signature.starts_with(&[0xFF, 0xD8]));
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE entity='delivery' AND data_after LIKE ?",
    )
    .bind(format!("%\"shipment_id\":{shipment_id}%"))
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

async fn status_of(state: &AppState, shipment_id: i32) -> String {
    sqlx::query_scalar("SELECT CAST(status AS CHAR) FROM dev_v_shipment WHERE id=?")
        .bind(shipment_id)
        .fetch_one(&state.database)
        .await
        .unwrap()
}

async fn call(
    api: &Router,
    state: &AppState,
    user: Option<i32>,
    method: &str,
    path: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let token = user.map(|id| state.jwt.issue(id, Purpose::Access).unwrap());
    call_with(api, token, method, path, payload).await
}

/// The extracted detail and registration answer as the monolith does, from
/// the service's own read models.
async fn check_standalone_detail_and_create(
    pool: &sqlx::MySqlPool,
    state: &AppState,
    standalone: &Router,
    id: i64,
    input: &Value,
) {
    let token = |id, permission: &str| {
        state
            .jwt
            .issue_access(
                id,
                AccountKind::Employee,
                AccessGrant {
                    department_id: Some(10),
                    permissions: vec![permission.into()],
                },
                now(),
            )
            .unwrap()
    };
    let manage = token(1, "shipments.manage");
    let accounting = token(2, "shipments.view_delivery");
    let path = format!("/api/v1/shipments/{id}");
    let (_, monolith) = call(&app(state.clone()), state, Some(1), "GET", &path, None).await;
    // The history names user 1, whose snapshot has not arrived yet.
    assert_eq!(
        call_with(standalone, Some(manage.clone()), "GET", &path, None)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let directory = |event_id, event| {
        shipments_api::directory::apply(
            pool,
            StoredEvent {
                id: event_id,
                envelope: EventEnvelope::new(event, None, chrono::Utc::now()),
            },
        )
    };
    directory(
        10,
        DomainEvent::UserProfileChanged {
            user_id: 1,
            name: "Logistics".into(),
            email: "logistics@amason.test".into(),
            active: true,
        },
    )
    .await
    .unwrap();
    let (status, detail) = call_with(standalone, Some(manage.clone()), "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail, monolith);
    let (status, summary) =
        call_with(standalone, Some(accounting.clone()), "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary, json!({"id":id,"delivered":false}));
    assert_eq!(
        call_with(
            standalone,
            Some(token(3, "orders.manage")),
            "GET",
            &path,
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call_with(
            standalone,
            Some(manage.clone()),
            "GET",
            "/api/v1/shipments/999999",
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    // A newer payment snapshot wins over a replayed older one.
    for (event_id, status) in [(12, "collected"), (11, "pending")] {
        directory(
            event_id,
            DomainEvent::ShipmentPaymentChanged {
                shipment_id: id as i32,
                status: status.into(),
                method: "card".into(),
                paid_at: Some("2026-12-21 09:30:00".into()),
            },
        )
        .await
        .unwrap();
    }
    let (_, detail) = call_with(standalone, Some(manage.clone()), "GET", &path, None).await;
    assert_eq!(
        detail["payment"],
        json!({"status":"collected","method":"card","paid_at":"2026-12-21T10:30:00+01:00"})
    );

    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS dev_event (id BIGINT PRIMARY KEY AUTO_INCREMENT, type VARCHAR(64), data JSON,
           actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40), published_at DATETIME(3))",
    )
    .execute(pool)
    .await
    .unwrap();
    let shipments = "/api/v1/shipments";
    assert_eq!(
        call_with(
            standalone,
            Some(accounting),
            "POST",
            shipments,
            Some(input.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let mut invalid = input.clone();
    invalid["recipient_postal_code"] = json!("2900");
    assert_eq!(
        call_with(
            standalone,
            Some(manage.clone()),
            "POST",
            shipments,
            Some(invalid)
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    // Customer 8 has no snapshot in the directory.
    let mut unknown = input.clone();
    unknown["customer_id"] = json!(8);
    assert_eq!(
        call_with(
            standalone,
            Some(manage.clone()),
            "POST",
            shipments,
            Some(unknown)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let mut heavy = input.clone();
    heavy["weight_grams"] = json!(9000);
    let (status, error) = call_with(
        standalone,
        Some(manage.clone()),
        "POST",
        shipments,
        Some(heavy),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "NO_APPLICABLE_RATE");
    let (status, created) = call_with(
        standalone,
        Some(manage),
        "POST",
        shipments,
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["customer"]["name"], "Amasón Test");
    assert_eq!(created["amount_cents"], 290);
    assert_eq!(created["recipient_email"], "fixture@amason.test");
    assert_eq!(created["history"][0]["changed_by"], "logistics@amason.test");
    assert!(created["payment"].is_null());
    let new_id = created["id"].as_i64().unwrap();
    let events: Vec<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT type,actor,CAST(data AS CHAR) FROM dev_event WHERE source='shipments-api' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].0, "user.audit_recorded");
    let audit: Value = serde_json::from_str(&events[0].2).unwrap();
    assert_eq!(
        (audit["user_id"].as_i64(), audit["entity_id"].as_i64()),
        (Some(1), Some(new_id))
    );
    assert_eq!(
        (events[1].0.as_str(), events[1].1.as_deref()),
        ("shipment.registered", Some("logistics@amason.test"))
    );
    let registered: Value = serde_json::from_str(&events[1].2).unwrap();
    assert_eq!(registered["tracking_code"], created["tracking_code"]);
    // Leave the rest of the test with the shipments it expects.
    sqlx::raw_sql(&format!(
        "DELETE FROM dev_shipment_status_history WHERE shipment_id={new_id};
         DELETE FROM dev_shipment WHERE id={new_id}; DELETE FROM dev_event;
         DELETE FROM dev_shipment_payment"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// An employee access token with the permissions the test database grants.
async fn employee_token(pool: &sqlx::MySqlPool, state: &AppState, user: i32) -> String {
    let permissions: Vec<String> = sqlx::query_scalar(
        "SELECT p.code FROM dev_user_role ur JOIN dev_role_permission rp ON rp.role_id=ur.role_id
         JOIN dev_permission p ON p.id=rp.permission_id WHERE ur.user_id=?",
    )
    .bind(user)
    .fetch_all(pool)
    .await
    .unwrap();
    state
        .jwt
        .issue_access(
            user,
            AccountKind::Employee,
            AccessGrant {
                department_id: Some(10),
                permissions,
            },
            now(),
        )
        .unwrap()
}

/// Status changes, cancellations and returns answer from shipments-api as
/// the monolith does, and stage their events and audit for the outbox.
async fn check_standalone_status_and_returns(
    pool: &sqlx::MySqlPool,
    state: &AppState,
    standalone: &Router,
    delivered_id: i64,
    return_id: i64,
) {
    let manage = employee_token(pool, state, 1).await;
    let accounting = employee_token(pool, state, 2).await;
    let input = json!({"type":"parcel","weight_grams":500,"length_cm":10,"width_cm":20,"height_cm":14,
        "customer_id":7,"sender_name":"Sender","sender_address":"Warehouse street","recipient_name":"Standalone",
        "recipient_address":"Other Street","recipient_postal_code":"29001","recipient_city":"Málaga"});
    let (status, created) = call_with(
        standalone,
        Some(manage.clone()),
        "POST",
        "/api/v1/shipments",
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    let item = format!("/api/v1/shipments/{id}");
    let status_path = format!("{item}/status");
    let (status, error) = call_with(
        standalone,
        Some(manage.clone()),
        "PATCH",
        &status_path,
        Some(json!({"status":"delivered"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "INVALID_SHIPMENT_TRANSITION");
    assert_eq!(
        call_with(
            standalone,
            Some(accounting),
            "PATCH",
            &status_path,
            Some(json!({"status":"paid"}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call_with(
            standalone,
            Some(manage.clone()),
            "PATCH",
            &status_path,
            Some(json!({"status":"paid","latitude":91.0,"longitude":0.0}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (status, changed) = call_with(
        standalone,
        Some(manage.clone()),
        "PATCH",
        &status_path,
        Some(json!({"status":"paid","latitude":36.72,"longitude":-4.42,"comment":"  Paid  "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["history"][1]["location"], "36.720000, -4.420000");
    assert_eq!(changed["history"][1]["changed_by"], "logistics@amason.test");
    assert_eq!(changed["history"][1]["comment"], "Paid");
    let (_, same) = call_with(
        standalone,
        Some(manage.clone()),
        "PATCH",
        &status_path,
        Some(json!({"status":"paid"})),
    )
    .await;
    assert_eq!(same["history"].as_array().unwrap().len(), 2);
    let (status, cancelled) = call_with(
        standalone,
        Some(manage.clone()),
        "POST",
        &format!("{item}/cancel"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    let events: Vec<(String, String)> = sqlx::query_as(
        "SELECT type,CAST(data AS CHAR) FROM dev_event WHERE source='shipments-api' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let kinds: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "user.audit_recorded",
            "shipment.registered",
            "user.audit_recorded",
            "shipment.status_changed",
            "user.audit_recorded",
            "shipment.status_changed",
            "shipment.cancelled"
        ]
    );
    let cancelled: Value = serde_json::from_str(&events[6].1).unwrap();
    assert_eq!(cancelled, json!({"shipment_id":id,"during_delivery":false}));

    let returns = json!({"recipient_postal_code":"28001","recipient_city":"Madrid"});
    let (status, error) = call_with(
        standalone,
        Some(manage.clone()),
        "POST",
        &format!("{item}/return"),
        Some(returns.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "SHIPMENT_NOT_RETURNABLE");
    let delivered_return = format!("/api/v1/shipments/{delivered_id}/return");
    let (status, error) = call_with(
        standalone,
        Some(manage.clone()),
        "POST",
        &delivered_return,
        Some(returns.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "RETURN_ALREADY_EXISTS");
    // The driver app's pickups: an employee with routes.drive and one without.
    let driver = employee_token(pool, state, 4).await;
    let (status, pickups) = call_with(
        standalone,
        Some(driver),
        "GET",
        "/api/v1/driver/returns",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pickups}");
    assert_eq!(pickups[0]["id"], return_id);
    assert_eq!(pickups[0]["pickup_address"], "Test Street");
    assert_eq!(
        call_with(
            standalone,
            Some(employee_token(pool, state, 1).await),
            "GET",
            "/api/v1/driver/returns",
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    // Once the first return is cancelled, another one can be registered.
    sqlx::query(
        "INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,user_id,changed_at)
         VALUES (?,2,'cancelled',1,UTC_TIMESTAMP())",
    )
    .bind(return_id)
    .execute(pool)
    .await
    .unwrap();
    let (status, returned) = call_with(
        standalone,
        Some(manage),
        "POST",
        &delivered_return,
        Some(returns),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{returned}");
    assert_eq!(returned["original_shipment_id"], delivered_id);
    assert_eq!(returned["recipient_name"], "Sender");
    assert_eq!(returned["sender_address"], "Test Street");
    assert_eq!(returned["recipient_city"], "Madrid");
    let audit: String = sqlx::query_scalar(
        "SELECT CAST(data AS CHAR) FROM dev_event WHERE source='shipments-api' AND type='user.audit_recorded'
         ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let after: Value = serde_json::from_str(
        serde_json::from_str::<Value>(&audit).unwrap()["after"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(after["original_shipment_id"], delivered_id);

    // Restore what the rest of the test expects.
    let new_return = returned["id"].as_i64().unwrap();
    sqlx::raw_sql(&format!(
        "DELETE FROM dev_shipment_status_history WHERE shipment_id IN ({id},{new_return})
           OR (shipment_id={return_id} AND sequence=2);
         DELETE FROM dev_shipment WHERE id IN ({id},{new_return}); DELETE FROM dev_event;"
    ))
    .execute(pool)
    .await
    .unwrap();
}

async fn call_with(
    api: &Router,
    token: Option<String>,
    method: &str,
    path: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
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
