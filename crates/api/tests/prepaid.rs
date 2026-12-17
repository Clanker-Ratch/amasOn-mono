use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
    payments::RedsysConfig,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::ZeroPadding};
use des::TdesEde3;
use domain::events::DomainEvent;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;

const KEY: [u8; 24] = [7; 24];
const CALLBACK: &str = "/api/v1/payments/redsys/notification";
const QUOTE: &str = "/api/v1/shipments/prepaid/quote";
const PREPAID: &str = "/api/v1/shipments/prepaid";

async fn setup() -> MySqlPool {
    let url = std::env::var("PREPAID_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_prepaid_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,email VARCHAR(150),active TINYINT(1),type VARCHAR(20));
         INSERT INTO dev_app_user VALUES (1,'ana@customer.test',1,'customer'),(2,'bea@customer.test',1,'customer'),
           (3,'staff@amason.test',1,'employee'),(4,'gone@customer.test',0,'customer');
         CREATE TABLE dev_customer (id INT PRIMARY KEY,user_id INT NULL,name VARCHAR(150),active TINYINT(1));
         INSERT INTO dev_customer VALUES (10,1,'Ana',1),(20,2,'Bea',1),(40,4,'Gone',1);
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
    token: Option<&str>,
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
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// What Redsys posts to the notification URL, signed with the order key.
async fn notify(
    api: &Router,
    reference: &str,
    amount: i32,
    response: &str,
    tampered: bool,
) -> StatusCode {
    let params = URL_SAFE_NO_PAD.encode(
        json!({
            "Ds_Order": reference, "Ds_Amount": amount.to_string(), "Ds_Response": response,
            "Ds_MerchantCode": "999123456", "Ds_Terminal": "001", "Ds_Currency": "978",
            "Ds_TransactionType": "0"
        })
        .to_string(),
    );
    let mut buffer = [0; 16];
    buffer[..reference.len()].copy_from_slice(reference.as_bytes());
    let derived_key = cbc::Encryptor::<TdesEde3>::new(&KEY.into(), &[0; 8].into())
        .encrypt_padded_mut::<ZeroPadding>(&mut buffer, reference.len())
        .unwrap();
    let mut hmac = Hmac::<Sha256>::new_from_slice(derived_key).unwrap();
    hmac.update(params.as_bytes());
    let mut signature = hmac.finalize().into_bytes();
    if tampered {
        signature[0] ^= 1;
    }
    let body = format!(
        "Ds_SignatureVersion=HMAC_SHA256_V1&Ds_MerchantParameters={params}&Ds_Signature={}",
        URL_SAFE_NO_PAD.encode(signature)
    );
    api.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(CALLBACK)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

fn request(point: i32) -> Value {
    json!({"type":"parcel","weight_grams":500,"length_cm":10,"width_cm":20,"height_cm":14,
        "sender_name":"Sender","sender_address":"Origin street 1","recipient_name":"Recipient",
        "recipient_address":"Destination street 2","recipient_postal_code":"29001","recipient_city":"Málaga",
        "recipient_email":"  recipient@amason.test ","pickup_point_id":point})
}

async fn count(pool: &MySqlPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn status_of(pool: &MySqlPool, code: &str) -> String {
    sqlx::query_scalar("SELECT CAST(status AS CHAR) FROM dev_v_shipment WHERE tracking_code=?")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn reference_of(pool: &MySqlPool, code: &str) -> String {
    sqlx::query_scalar(
        "SELECT p.redsys_reference FROM dev_payment p JOIN dev_shipment s ON s.id=p.shipment_id WHERE s.tracking_code=?",
    )
    .bind(code)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_prepaid_test"]
async fn a_customer_quotes_prepays_and_gets_a_receipt() {
    let pool = setup().await;
    let jwt = Jwt::new(&[1; 32]).unwrap();
    let token = |user| {
        jwt.issue_for(user, Purpose::Access, AccountKind::Customer)
            .unwrap()
    };
    let (ana, bea) = (token(1), token(2));
    let state = AppState::new(jwt.clone(), pool.clone());
    let api = app(state.clone());

    // Sending a parcel needs a customer account.
    for other in [None, Some(token(3)), Some(token(4))] {
        let (status, _) = call(&api, other.as_deref(), "POST", QUOTE, Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(&api, other.as_deref(), "POST", PREPAID, Some(request(1))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // An employee token is authenticated, just not a customer.
    let staff = jwt.issue(3, Purpose::Access).unwrap();
    let (status, _) = call(&api, Some(&staff), "POST", QUOTE, Some(json!({}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Quote by weight and volume: the cheapest active rate that fits.
    let parcel = |weight: i32, side: i32| json!({"type":"parcel","weight_grams":weight,"length_cm":side,"width_cm":10,"height_cm":10});
    let (status, small) = call(&api, Some(&ana), "POST", QUOTE, Some(parcel(900, 20))).await;
    assert_eq!(
        (status, &small["price_cents"], &small["rate"]["name"]),
        (StatusCode::OK, &json!(290), &json!("Small"))
    );
    // Light but too long for Small, so the volume decides the rate.
    let (_, long) = call(&api, Some(&ana), "POST", QUOTE, Some(parcel(900, 60))).await;
    assert_eq!(long["rate"]["name"], "Large");
    let (status, _) = call(&api, Some(&ana), "POST", QUOTE, Some(parcel(9000, 20))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(&api, Some(&ana), "POST", QUOTE, Some(parcel(0, 20))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Without the Redsys sandbox configured nothing is created.
    let (status, body) = call(&api, Some(&ana), "POST", PREPAID, Some(request(1))).await;
    assert_eq!(
        (status, &body["code"]),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            &json!("REDSYS_UNAVAILABLE")
        )
    );
    assert_eq!(count(&pool, "dev_shipment").await, 0);
    assert_eq!(count(&pool, "dev_payment").await, 0);

    let config = RedsysConfig::new(
        "999123456",
        "1",
        &STANDARD.encode(KEY),
        "https://example.test",
    )
    .unwrap();
    let state = state.with_redsys(Some(config));
    let mut events = state.events.subscribe();
    let api = app(state);
    for point in [2, 99] {
        let (status, _) = call(&api, Some(&ana), "POST", PREPAID, Some(request(point))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{point}");
    }
    let mut unknown = request(1);
    unknown["customer_id"] = json!(20);
    let (status, _) = call(&api, Some(&ana), "POST", PREPAID, Some(unknown)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(count(&pool, "dev_shipment").await, 0);

    let (status, created) = call(&api, Some(&ana), "POST", PREPAID, Some(request(1))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["tracking_code"].as_str().unwrap().to_owned();
    assert_eq!(created["amount_cents"], 290);
    let reference = reference_of(&pool, &code).await;
    assert!(
        created["payment_url"]
            .as_str()
            .unwrap()
            .contains(&reference)
    );
    let (owner, point, by, recipient_email): (i32, Option<i32>, Option<i32>, Option<String>) = sqlx::query_as(
        "SELECT customer_id,pickup_point_id,created_by,recipient_email FROM dev_shipment WHERE tracking_code=?",
    )
    .bind(&code)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (owner, point, by, recipient_email.as_deref()),
        (10, Some(1), Some(1), Some("recipient@amason.test"))
    );
    let payment: (i32, String) = sqlx::query_as(
        "SELECT amount_cents,CAST(status AS CHAR) FROM dev_payment WHERE redsys_reference=?",
    )
    .bind(&reference)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payment, (290, "pending".to_owned()));
    assert_eq!(status_of(&pool, &code).await, "registered");
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentRegistered { .. }
    ));

    // No receipt until the payment is confirmed, and only for its owner.
    let receipt = format!("{PREPAID}/{code}/receipt");
    let (status, body) = call(&api, Some(&ana), "GET", &receipt, None).await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("PAYMENT_PENDING"))
    );
    let (status, _) = call(&api, Some(&bea), "GET", &receipt, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&api, None, "GET", &receipt, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Only a correctly signed notification collects the payment.
    assert_ne!(
        notify(&api, &reference, 290, "0000", true).await,
        StatusCode::OK
    );
    assert_eq!(status_of(&pool, &code).await, "registered");
    assert_eq!(
        notify(&api, &reference, 290, "0000", false).await,
        StatusCode::OK
    );
    assert_eq!(
        notify(&api, &reference, 290, "0000", false).await,
        StatusCode::OK
    );
    assert_eq!(status_of(&pool, &code).await, "paid");
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ShipmentStatusChanged { ref from, ref to, .. } if from == "registered" && to == "paid"
    ));
    assert!(
        events.try_recv().is_err(),
        "a repeated notification must not publish again"
    );
    assert_eq!(count(&pool, "dev_shipment_status_history").await, 2);

    let (status, body) = call(&api, Some(&ana), "GET", &receipt, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "awaiting_drop_off");
    assert_eq!(body["drop_off_code"], code.as_str());
    assert_eq!(body["amount_cents"], 290);
    assert_eq!(body["pickup_point"]["name"], "Kiosk Centro");
    assert!(body["paid_at"].as_str().unwrap().contains("+0"), "{body}");
    assert!(body.get("sender_name").is_none());

    // A refused card leaves the shipment waiting for payment.
    let (_, declined) = call(&api, Some(&bea), "POST", PREPAID, Some(request(1))).await;
    let declined_code = declined["tracking_code"].as_str().unwrap();
    assert_eq!(
        notify(
            &api,
            &reference_of(&pool, declined_code).await,
            290,
            "0190",
            false
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(status_of(&pool, declined_code).await, "registered");

    // Paid after a cancellation: the payment is recorded, the status stays.
    let (_, late) = call(&api, Some(&ana), "POST", PREPAID, Some(request(1))).await;
    let late_code = late["tracking_code"].as_str().unwrap();
    sqlx::query(
        "INSERT INTO dev_shipment_status_history (shipment_id,sequence,status,changed_at)
         SELECT id,2,'cancelled',UTC_TIMESTAMP() FROM dev_shipment WHERE tracking_code=?",
    )
    .bind(late_code)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        notify(
            &api,
            &reference_of(&pool, late_code).await,
            290,
            "0000",
            false
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(status_of(&pool, late_code).await, "cancelled");
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE user_id IS NULL AND entity='shipment'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 2);
}
