use std::{collections::BTreeMap, sync::Arc};

use api::{
    AppState, app, confirm_payment,
    jwt::Jwt,
    payments::{FakeGateway, PaymentError, PaymentGateway, PaymentRequest, PaymentStart},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use domain::events::DomainEvent;
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;

/// Sends the customer to a POS and keeps the payment pending, like Redsys.
struct RedirectGateway;

impl PaymentGateway for RedirectGateway {
    fn start(&self, request: &PaymentRequest<'_>) -> Result<PaymentStart, PaymentError> {
        Ok(PaymentStart::Redirect {
            url: "https://pos.example.test/pay".into(),
            fields: BTreeMap::from([("Ds_Order".into(), request.reference.into())]),
        })
    }
}

async fn setup() -> MySqlPool {
    let url = std::env::var("PREPAID_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_prepaid_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_customer (id INT PRIMARY KEY AUTO_INCREMENT,type ENUM('individual','company') NOT NULL,
           tax_id VARCHAR(15) NOT NULL UNIQUE,name VARCHAR(150) NOT NULL,email VARCHAR(150),phone VARCHAR(20),
           active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_customer (type,tax_id,name,active) VALUES ('company','B12345678','Existing company',1),
           ('individual','X0000001','Blocked person',0);
         CREATE TABLE dev_rate (id INT PRIMARY KEY,type ENUM('letter','parcel'),name VARCHAR(80),max_weight_g INT,
           max_length_cm SMALLINT,max_width_cm SMALLINT,max_height_cm SMALLINT,price_cents INT,active TINYINT(1));
         INSERT INTO dev_rate VALUES (1,'parcel','Small',1000,25,15,10,290,1),(2,'parcel','Large',3000,70,50,35,590,1),
           (3,'parcel','Inactive',5000,NULL,NULL,NULL,100,0),(4,'letter','Envelope',500,NULL,NULL,NULL,120,1);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT NOT NULL,rate_id INT NOT NULL,sender_name VARCHAR(150),sender_address VARCHAR(200),
           recipient_name VARCHAR(150),recipient_phone VARCHAR(20),recipient_email VARCHAR(150),recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5),recipient_city VARCHAR(80),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,
           height_cm SMALLINT,amount_cents INT,original_shipment_id INT NULL,pickup_point_id INT NULL,created_by INT NULL,
           created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0);
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           user_id INT NULL,latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,
           UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status,h.sequence AS status_sequence FROM dev_shipment s
           LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),
           city VARCHAR(80),active TINYINT(1));
         INSERT INTO dev_pickup_point VALUES (1,'Kiosk Centro','Calle Larios 1','29001','Málaga',1),
           (2,'Closed point','Calle Cerrada 2','29002','Málaga',0);
         CREATE TABLE dev_payment (id INT PRIMARY KEY AUTO_INCREMENT,invoice_id INT NULL,shipment_id INT NULL,amount_cents INT NOT NULL,
           method ENUM('cash','card','redsys','bank_transfer') NOT NULL,installment_number TINYINT NOT NULL DEFAULT 1,
           status ENUM('pending','collected','failed','refunded') NOT NULL DEFAULT 'pending',redsys_reference VARCHAR(40) UNIQUE,
           paid_at DATETIME NULL,active_key TINYINT AS (IF(status IN ('pending','collected'),1,NULL)) VIRTUAL,
           UNIQUE KEY uq_shipment_installment (shipment_id,installment_number,active_key));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT NULL,action VARCHAR(20),entity VARCHAR(50),
           entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

async fn call(
    api: &Router,
    method: &str,
    path: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(payload.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 262144).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn request(point: i32, tax_id: &str) -> Value {
    json!({"type":"parcel","weight_grams":500,"length_cm":10,"width_cm":20,"height_cm":14,
        "sender_name":"Sender","sender_address":"Origin street 1","recipient_name":"Recipient",
        "recipient_address":"Destination street 2","recipient_postal_code":"29001","recipient_city":"Málaga",
        "recipient_email":"  recipient@amason.test ","pickup_point_id":point,
        "payer":{"name":"  Guest Payer ","email":"guest@amason.test","tax_id":tax_id,"phone":"  "}})
}

async fn count(pool: &MySqlPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_prepaid_test"]
async fn quotes_prepays_and_gives_a_receipt_without_an_account() {
    let pool = setup().await;
    let jwt = Jwt::new(&[1; 32]).unwrap();
    let state = AppState::new(jwt, pool.clone());
    let quote = "/api/v1/public/shipments/quote";
    let shipments = "/api/v1/public/shipments";

    // Quote by weight and volume: the cheapest active rate that fits.
    let api = app(state.clone());
    let parcel = |weight: i32, side: i32| json!({"type":"parcel","weight_grams":weight,"length_cm":side,"width_cm":10,"height_cm":10});
    let (status, small) = call(&api, "POST", quote, Some(parcel(900, 20))).await;
    assert_eq!(
        (status, &small["price_cents"], &small["rate"]["name"]),
        (StatusCode::OK, &json!(290), &json!("Small"))
    );
    // Light but too long for Small, so the volume decides the rate.
    let (_, long) = call(&api, "POST", quote, Some(parcel(900, 60))).await;
    assert_eq!(long["rate"]["name"], "Large");
    let (status, _) = call(&api, "POST", quote, Some(parcel(9000, 20))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(&api, "POST", quote, Some(parcel(0, 20))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Without a configured gateway nothing is created.
    let (status, body) = call(&api, "POST", shipments, Some(request(1, "Y1234567"))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["code"], "PAYMENT_UNAVAILABLE");
    assert_eq!(count(&pool, "dev_shipment").await, 0);
    assert_eq!(count(&pool, "dev_payment").await, 0);
    assert_eq!(count(&pool, "dev_customer").await, 2);

    // The POS flow: pending until the confirmation arrives.
    let state = state.with_payment_gateway(Arc::new(RedirectGateway));
    let mut events = state.events.subscribe();
    let api = app(state.clone());
    for (point, tax_id, expected) in [
        (2, "Y1234567", StatusCode::UNPROCESSABLE_ENTITY),
        (99, "Y1234567", StatusCode::UNPROCESSABLE_ENTITY),
        (1, "X0000001", StatusCode::UNPROCESSABLE_ENTITY),
        (1, "no", StatusCode::BAD_REQUEST),
    ] {
        let (status, body) = call(&api, "POST", shipments, Some(request(point, tax_id))).await;
        assert_eq!(status, expected, "{point} {tax_id}: {body}");
    }
    let mut unknown = request(1, "Y1234567");
    unknown["surprise"] = json!(1);
    let (status, _) = call(&api, "POST", shipments, Some(unknown)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(count(&pool, "dev_shipment").await, 0);
    assert_eq!(count(&pool, "dev_customer").await, 2);

    let (status, created) = call(&api, "POST", shipments, Some(request(1, "y1234567"))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["tracking_code"].as_str().unwrap().to_owned();
    assert_eq!(created["amount_cents"], 290);
    assert_eq!(created["payment"]["status"], "pending");
    assert_eq!(
        created["payment"]["redirect"]["url"],
        "https://pos.example.test/pay"
    );
    let reference = created["payment"]["redirect"]["fields"]["Ds_Order"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(reference.len(), 12);
    let (customer, tax_id, name, email, phone): (i32, String, String, String, Option<String>) =
        sqlx::query_as(
            "SELECT id,tax_id,name,email,phone FROM dev_customer WHERE tax_id='Y1234567'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        (tax_id.as_str(), name.as_str(), email.as_str(), phone),
        ("Y1234567", "Guest Payer", "guest@amason.test", None)
    );
    let (status, point, owner, recipient_email): (String, Option<i32>, i32, Option<String>) = sqlx::query_as(
        "SELECT CAST(status AS CHAR),pickup_point_id,customer_id,recipient_email FROM dev_v_shipment WHERE tracking_code=?",
    )
    .bind(&code)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), point, owner, recipient_email.as_deref()),
        (
            "registered",
            Some(1),
            customer,
            Some("recipient@amason.test")
        )
    );
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentRegistered { .. }
    ));

    let receipt = format!("{shipments}/{code}/receipt");
    let (status, body) = call(&api, "GET", &receipt, None).await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("PAYMENT_PENDING"))
    );
    let (status, _) = call(
        &api,
        "GET",
        &format!("{shipments}/AMS-UNKNOWN/receipt"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    confirm_payment(&state, &reference).await.unwrap();
    confirm_payment(&state, &reference).await.unwrap();
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentStatusChanged { ref from, ref to, .. } if from == "registered" && to == "paid"
    ));
    assert!(
        events.try_recv().is_err(),
        "a repeated confirmation must not publish again"
    );
    let history: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_shipment_status_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(history, 2);
    let (status, body) = call(&api, "GET", &receipt, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "awaiting_drop_off");
    assert_eq!(body["drop_off_code"], code.as_str());
    assert_eq!(body["amount_cents"], 290);
    assert_eq!(body["pickup_point"]["name"], "Kiosk Centro");
    assert!(body["paid_at"].as_str().unwrap().contains("+0"), "{body}");
    assert!(body.get("sender_name").is_none());
    assert_eq!(
        confirm_payment(&state, "999999999999")
            .await
            .unwrap_err()
            .to_string(),
        "Payment not found"
    );

    // The same tax ID reuses the customer instead of creating another one.
    let (status, _) = call(&api, "POST", shipments, Some(request(1, "Y1234567"))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(count(&pool, "dev_customer").await, 3);

    // Paid after a cancellation: the payment is recorded, the status stays.
    let (_, third) = call(&api, "POST", shipments, Some(request(1, "B12345678"))).await;
    let third_reference = third["payment"]["redirect"]["fields"]["Ds_Order"]
        .as_str()
        .unwrap();
    sqlx::query(
        "INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at)
        SELECT id,2,'cancelled',UTC_TIMESTAMP() FROM dev_shipment WHERE tracking_code=?",
    )
    .bind(third["tracking_code"].as_str().unwrap())
    .execute(&pool)
    .await
    .unwrap();
    confirm_payment(&state, third_reference).await.unwrap();
    let last: String =
        sqlx::query_scalar("SELECT CAST(status AS CHAR) FROM dev_v_shipment WHERE tracking_code=?")
            .bind(third["tracking_code"].as_str().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(last, "cancelled");
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE user_id IS NULL AND entity='shipment'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 5);

    // A gateway that collects at once (development): the receipt is ready.
    let api = app(state.clone().with_payment_gateway(Arc::new(FakeGateway)));
    let (status, paid) = call(&api, "POST", shipments, Some(request(1, "Z7654321"))).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    assert_eq!(paid["payment"]["status"], "collected");
    let (status, body) = call(
        &api,
        "GET",
        &format!(
            "{shipments}/{}/receipt",
            paid["tracking_code"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(
        (status, &body["status"]),
        (StatusCode::OK, &json!("awaiting_drop_off"))
    );
}
