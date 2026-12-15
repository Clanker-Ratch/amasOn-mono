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
           original_shipment_id INT NULL,is_return TINYINT(1) AS (original_shipment_id IS NOT NULL) VIRTUAL,pickup_point_id INT NULL,
           created_by INT,created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           user_id INT, latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,
           UNIQUE KEY (shipment_id,sequence));
         CREATE TABLE dev_route_stop (id INT PRIMARY KEY,route_id INT,stop_order SMALLINT,
           type ENUM('delivery','pickup','pickup_point'),shipment_id INT,
           status ENUM('pending','done','cancelled','failed','reassigned'),estimated_time DATETIME);
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status,h.sequence AS status_sequence,h.changed_at AS status_changed_at,
           (SELECT t.estimated_time FROM dev_route_stop t WHERE t.shipment_id=s.id AND t.status<>'reassigned' ORDER BY t.id DESC LIMIT 1) AS estimated_time
           FROM dev_shipment s LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,city VARCHAR(80));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,
           data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_driver (id INT PRIMARY KEY,user_id INT);
         INSERT INTO dev_driver VALUES (10,4),(20,5);
         CREATE TABLE dev_vehicle_assignment (id INT PRIMARY KEY,driver_id INT);
         INSERT INTO dev_vehicle_assignment VALUES (50,10);
         CREATE TABLE dev_route (id INT PRIMARY KEY,assignment_id INT,status ENUM('proposed','confirmed','in_progress','closed'));
         INSERT INTO dev_route VALUES (60,50,'confirmed');",
    ).execute(&pool).await.unwrap();
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone());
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
