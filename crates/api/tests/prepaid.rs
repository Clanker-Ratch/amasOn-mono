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
           (3,'staff@amason.test',1,'employee'),(4,'gone@customer.test',0,'customer'),
           (101,'nexo@company.test',1,'customer'),(102,'brisa@company.test',1,'customer'),(103,'closed@company.test',1,'customer'),(104,'new@company.test',1,'customer');
         CREATE TABLE dev_customer (id INT PRIMARY KEY,user_id INT NULL,name VARCHAR(150),active TINYINT(1),
           type ENUM('individual','company') NOT NULL DEFAULT 'individual',
           billing_approved TINYINT(1) NOT NULL DEFAULT 0);
         INSERT INTO dev_customer VALUES (10,1,'Ana',1,'individual',0),(20,2,'Bea',1,'individual',0),(40,4,'Gone',1,'individual',0),
           (110,101,'Nexo Sur',1,'company',1),(120,102,'Brisa Papel',1,'company',1),(130,103,'Closed',0,'company',1),
           (140,104,'Not approved',1,'company',0);
         CREATE TABLE dev_rate (id INT PRIMARY KEY,type ENUM('letter','parcel'),name VARCHAR(80),max_weight_g INT,
           max_length_cm SMALLINT,max_width_cm SMALLINT,max_height_cm SMALLINT,price_cents INT,active TINYINT(1));
         INSERT INTO dev_rate VALUES (1,'parcel','Small',1000,25,15,10,290,1),(2,'parcel','Large',3000,70,50,35,590,1),
           (3,'parcel','Inactive',5000,NULL,NULL,NULL,100,0),(4,'letter','Envelope',500,NULL,NULL,NULL,120,1);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY,status VARCHAR(20));
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT NOT NULL,order_id INT NULL,rate_id INT NOT NULL,sender_name VARCHAR(150),sender_address VARCHAR(200),
           recipient_name VARCHAR(150),recipient_phone VARCHAR(20),recipient_email VARCHAR(150),recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5),recipient_city VARCHAR(80),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,
           height_cm SMALLINT,amount_cents INT,original_shipment_id INT NULL,pickup_point_id INT NULL,point_number INT NULL,collect_at_sender TINYINT(1) NOT NULL DEFAULT 0,drop_off_pickup_point_id INT NULL,sender_postal_code CHAR(5),sender_city VARCHAR(80),sender_latitude DECIMAL(9,6),sender_longitude DECIMAL(9,6),created_by INT NULL,
           created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0,
           UNIQUE KEY uq_shipment_point_number (pickup_point_id,point_number));
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status ENUM('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
           user_id INT NULL,latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,
           UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status,h.sequence AS status_sequence FROM dev_shipment s
           LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(
             SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),
           city VARCHAR(80),active TINYINT(1),last_shipment_number INT NOT NULL DEFAULT 0);
         INSERT INTO dev_pickup_point VALUES (1,'Kiosk Centro','Calle Larios 1','29001','Málaga',1,0),
           (2,'Closed point','Calle Cerrada 2','29002','Málaga',0,0);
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
    sqlx::raw_sql(include_str!(
        "../../../docs/database/0020_create_shipment_reception.sql"
    ))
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
        "recipient_email":"  recipient@amason.test ","drop_off_point_id":point})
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
        (10, None, Some(1), Some("recipient@amason.test")),
        "without a delivery point the parcel goes to the recipient's address"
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
    assert_eq!(body["drop_off_point"]["name"], "Kiosk Centro");
    assert!(body["paid_at"].as_str().unwrap().contains("+0"), "{body}");
    assert!(body.get("sender_name").is_none());

    // The customer's own list, with the same status as the receipt.
    let mine = "/api/v1/account/shipments";
    let (status, body) = call(&api, Some(&ana), "GET", mine, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(body[0]["tracking_code"], code.as_str());
    assert_eq!(body[0]["status"], "awaiting_drop_off");
    assert_eq!(body[0]["prepaid"], true);
    assert!(body[0]["created_at"].as_str().unwrap().contains("+0"));
    let (status, body) = call(&api, Some(&bea), "GET", mine, None).await;
    assert_eq!((status, body), (StatusCode::OK, json!([])));
    let (status, _) = call(&api, None, "GET", mine, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let staff = jwt.issue(3, Purpose::Access).unwrap();
    let (status, _) = call(&api, Some(&staff), "GET", mine, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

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

    pickup_point_receives_prepaid_parcels(&api, &pool, &jwt, &ana).await;
    shipments_are_numbered_per_pickup_point(&api, &pool, &ana).await;
    parcels_are_collected_at_home_or_dropped_off(&api, &pool, &jwt, &ana).await;
    companies_register_shipments_billed_by_invoice(&api, &pool, &jwt, &ana).await;
}

/// Creates a prepaid shipment of the given declared weight at point 1 and
/// pays it, as the customer does before going to the point.
/// Each pickup point counts its shipments on its own (#534). It runs at the
/// end of the main test because every test of this file rebuilds the same
/// database, so two of them cannot run in parallel.
async fn shipments_are_numbered_per_pickup_point(api: &Router, pool: &MySqlPool, ana: &str) {
    let prepay = |point: i32| async move {
        let mut body = request(1);
        body["delivery_point_id"] = json!(point);
        let (status, body) = call(api, Some(ana), "POST", PREPAID, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["delivery_point_id"], point);
        body["point_number"].as_i64().unwrap()
    };
    // Point 3 (added by the reception test) has no numbered shipment: it starts
    // at 1 whatever point 1 already holds.
    let first_at_one = prepay(1).await;
    assert_eq!(prepay(3).await, 1);
    assert_eq!(prepay(1).await, first_at_one + 1);
    assert_eq!(prepay(3).await, 2);

    // The pair is unique in the database and the counters follow the numbers.
    let counters: Vec<(i32, i32)> =
        sqlx::query_as("SELECT id,last_shipment_number FROM dev_pickup_point ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(counters[0], (1, first_at_one as i32 + 1));
    assert_eq!(counters[1], (2, 0));
    assert_eq!(counters[2], (3, 2));
    let duplicates: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT 1 FROM dev_shipment WHERE pickup_point_id IS NOT NULL
         GROUP BY pickup_point_id,point_number HAVING COUNT(*)>1) d",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(duplicates, 0);

    // A refused prepayment (closed point) does not use a number.
    let before = count(pool, "dev_shipment").await;
    let mut closed = request(1);
    closed["delivery_point_id"] = json!(2);
    let (status, _) = call(api, Some(ana), "POST", PREPAID, Some(closed)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(count(pool, "dev_shipment").await, before);
}

/// #588: the way in (home collection or drop-off point) and the way out
/// (address or delivery point) are chosen apart.
async fn parcels_are_collected_at_home_or_dropped_off(
    api: &Router,
    pool: &MySqlPool,
    jwt: &Jwt,
    ana: &str,
) {
    let base = || {
        let mut body = request(1);
        body.as_object_mut().unwrap().remove("drop_off_point_id");
        body
    };
    let mut collected = base();
    collected["collect_at_sender"] = json!(true);
    collected["sender_postal_code"] = json!("29620");
    collected["sender_city"] = json!("Torremolinos");

    // One way in, never none or both, and the driver needs the whole address.
    let mut both = collected.clone();
    both["drop_off_point_id"] = json!(1);
    let mut no_city = collected.clone();
    no_city.as_object_mut().unwrap().remove("sender_city");
    let mut bad_code = collected.clone();
    bad_code["sender_postal_code"] = json!("2962");
    for invalid in [base(), both, no_city, bad_code] {
        let (status, body) = call(api, Some(ana), "POST", PREPAID, Some(invalid.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid} {body}");
    }

    let (status, created) = call(api, Some(ana), "POST", PREPAID, Some(collected)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["collect_at_sender"], true);
    assert_eq!(created["drop_off_point_id"], Value::Null);
    assert_eq!(created["point_number"], Value::Null);
    let code = created["tracking_code"].as_str().unwrap();
    let reference = reference_of(pool, code).await;
    assert_eq!(
        notify(api, &reference, 290, "0000", false).await,
        StatusCode::OK
    );
    // Paid and waiting for the driver, not for the sender.
    let receipt = format!("{PREPAID}/{code}/receipt");
    let (status, body) = call(api, Some(ana), "GET", &receipt, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "paid");
    assert_eq!(body["collect_at_sender"], true);
    assert_eq!(body["sender_city"], "Torremolinos");
    assert_eq!(body["drop_off_point"], Value::Null);
    assert_eq!(body["pickup_point"], Value::Null);
    let (_, mine) = call(api, Some(ana), "GET", "/api/v1/account/shipments", None).await;
    assert_eq!(
        (&mine[0]["status"], &mine[0]["prepaid"]),
        (&json!("paid"), &json!(true))
    );

    // Dropped off at point 1 to be collected by the recipient at point 3.
    let mut across = base();
    across["drop_off_point_id"] = json!(1);
    across["delivery_point_id"] = json!(3);
    let (status, created) = call(api, Some(ana), "POST", PREPAID, Some(across)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["drop_off_point_id"], 1);
    let code = created["tracking_code"].as_str().unwrap();
    let reference = reference_of(pool, code).await;
    assert_eq!(
        notify(api, &reference, 290, "0000", false).await,
        StatusCode::OK
    );
    let (_, body) = call(
        api,
        Some(ana),
        "GET",
        &format!("{PREPAID}/{code}/receipt"),
        None,
    )
    .await;
    assert_eq!(body["drop_off_point"]["name"], "Kiosk Centro");
    assert_eq!(body["pickup_point"]["name"], "Other kiosk");

    // The drop-off point receives it; the delivery point does not yet.
    let measured = json!({"drop_off_code":code,"weight_grams":500,"length_cm":10,"width_cm":20,"height_cm":14});
    let receive = "/api/v1/pickup-point/receive";
    let other = jwt.issue(7, Purpose::Access).unwrap();
    let (status, _) = call(api, Some(&other), "POST", receive, Some(measured.clone())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let point = jwt.issue(6, Purpose::Access).unwrap();
    let (status, done) = call(api, Some(&point), "POST", receive, Some(measured)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["label"]["pickup_point"], "Other kiosk");
    let received_at: i32 = sqlx::query_scalar(
        "SELECT r.pickup_point_id FROM dev_shipment_reception r
         JOIN dev_shipment s ON s.id=r.shipment_id WHERE s.tracking_code=?",
    )
    .bind(code)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(received_at, 1);
}

async fn paid_parcel(
    api: &Router,
    pool: &MySqlPool,
    customer: &str,
    weight: i32,
    pay: bool,
) -> String {
    let mut body = request(1);
    body["weight_grams"] = json!(weight);
    let (status, created) = call(api, Some(customer), "POST", PREPAID, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["tracking_code"].as_str().unwrap().to_owned();
    if pay {
        let amount = created["amount_cents"].as_i64().unwrap() as i32;
        let reference = reference_of(pool, &code).await;
        assert_eq!(
            notify(api, &reference, amount, "0000", false).await,
            StatusCode::OK
        );
    }
    code
}

/// PTO-02. User 6 runs point 1 and user 7 runs point 3; `matching` is the
/// parcel of the first part of the test, already paid at point 1.
async fn pickup_point_receives_prepaid_parcels(
    api: &Router,
    pool: &MySqlPool,
    jwt: &Jwt,
    customer: &str,
) {
    const RECEIVE: &str = "/api/v1/pickup-point/receive";
    sqlx::raw_sql(
        "ALTER TABLE dev_pickup_point ADD COLUMN user_id INT NULL,ADD COLUMN collaborator_id INT NULL;
         CREATE TABLE dev_v_collaborator (id INT PRIMARY KEY,user_id INT,active TINYINT(1),is_pickup_point INT);
         INSERT INTO dev_app_user VALUES (6,'point@amason.test',1,'employee'),(7,'other@amason.test',1,'employee');
         INSERT INTO dev_pickup_point (id,name,address,postal_code,city,active) VALUES (3,'Other kiosk','Calle Sur 3','29003','Málaga',1);
         UPDATE dev_pickup_point SET user_id=6 WHERE id=1;
         UPDATE dev_pickup_point SET user_id=7 WHERE id=3;",
    )
    .execute(pool)
    .await
    .unwrap();
    let point = jwt.issue(6, Purpose::Access).unwrap();
    let other = jwt.issue(7, Purpose::Access).unwrap();
    let staff = jwt.issue(3, Purpose::Access).unwrap();
    let measured = |code: &str, weight: i32| json!({"drop_off_code":code,"weight_grams":weight,"length_cm":10,"width_cm":20,"height_cm":14});

    // Only the user of a point, never a customer or other staff.
    let probe = measured("X", 500);
    for token in [None, Some(customer), Some(staff.as_str())] {
        let (status, _) = call(api, token, "POST", RECEIVE, Some(probe.clone())).await;
        assert!(
            matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN),
            "{status}"
        );
    }
    let (status, _) = call(api, Some(&point), "POST", RECEIVE, Some(measured("X", 0))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured("NOPE", 500)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Not paid yet, or at another point: it cannot be received.
    let unpaid = paid_parcel(api, pool, customer, 500, false).await;
    let (status, body) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured(&unpaid, 500)),
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("PAYMENT_PENDING"))
    );
    let same = paid_parcel(api, pool, customer, 500, true).await;
    let (status, _) = call(
        api,
        Some(&other),
        "POST",
        RECEIVE,
        Some(measured(&same, 500)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The parcel of an order that ends at this point was never dropped off here.
    // An order's shipment has a delivery point and no drop-off point.
    let set_order = "UPDATE dev_shipment SET order_id=?,pickup_point_id=IF(? IS NULL,NULL,1),
         drop_off_pickup_point_id=IF(? IS NULL,1,NULL) WHERE tracking_code=?";
    let link = async |order: Option<i32>| {
        sqlx::query(set_order)
            .bind(order)
            .bind(order)
            .bind(order)
            .bind(&same)
            .execute(pool)
            .await
            .unwrap()
    };
    link(Some(1)).await;
    let parcel = Some(measured(&same, 500));
    let (status, _) = call(api, Some(&point), "POST", RECEIVE, parcel).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    link(None).await;

    // What the point measures matches the quote: received, with its label.
    let (status, done) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured(&same, 500)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["result"], "received");
    assert_eq!(done["extra_payment_cents"], 0);
    assert_eq!(done["payment_url"], Value::Null);
    assert_eq!(done["label"]["recipient_name"], "Recipient");
    // No delivery point: the label sends the parcel to the recipient's address.
    assert_eq!(done["label"]["pickup_point"], Value::Null);
    assert_eq!(status_of(pool, &same).await, "in_warehouse");
    let (status, body) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured(&same, 500)),
    )
    .await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::CONFLICT, &json!("NOT_AWAITING_DROP_OFF"))
    );

    // A heavier parcel changes the price: nothing is stored until the
    // customer answers, a refusal keeps it waiting and an agreement charges
    // the difference with a second payment.
    let heavy = paid_parcel(api, pool, customer, 500, true).await;
    let (status, asked) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured(&heavy, 1500)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    assert_eq!(
        (
            &asked["result"],
            &asked["quoted_cents"],
            &asked["real_cents"],
            &asked["difference_cents"]
        ),
        (
            &json!("price_changed"),
            &json!(290),
            &json!(590),
            &json!(300)
        )
    );
    let mut refused = measured(&heavy, 1500);
    refused["customer_agrees"] = json!(false);
    let (_, body) = call(api, Some(&point), "POST", RECEIVE, Some(refused)).await;
    assert_eq!(body["result"], "declined");
    assert_eq!(status_of(pool, &heavy).await, "paid");
    let refused_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_shipment_reception r JOIN dev_shipment s ON s.id=r.shipment_id WHERE s.tracking_code=?",
    )
    .bind(&heavy)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(refused_rows, 0, "a refusal stores nothing");
    let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_payment p JOIN dev_shipment s ON s.id=p.shipment_id WHERE s.tracking_code=? AND p.installment_number=2")
        .bind(&heavy).fetch_one(pool).await.unwrap();
    assert_eq!(waiting, 0);
    let mut agreed = measured(&heavy, 1500);
    agreed["customer_agrees"] = json!(true);
    agreed["accepted_price_cents"] = json!(580);
    let (status, repriced) = call(api, Some(&point), "POST", RECEIVE, Some(agreed.clone())).await;
    assert_eq!(status, StatusCode::OK, "{repriced}");
    assert_eq!(repriced["result"], "price_changed");
    assert_eq!(repriced["real_cents"], 590);
    assert_eq!(status_of(pool, &heavy).await, "paid");
    agreed["accepted_price_cents"] = json!(590);
    let (status, done) = call(api, Some(&point), "POST", RECEIVE, Some(agreed)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        (&done["extra_payment_cents"], &done["amount_cents"]),
        (&json!(300), &json!(590))
    );
    assert_eq!(status_of(pool, &heavy).await, "in_warehouse");
    let (reference, amount, state): (String, i32, String) = sqlx::query_as("SELECT p.redsys_reference,p.amount_cents,CAST(p.status AS CHAR) FROM dev_payment p JOIN dev_shipment s ON s.id=p.shipment_id WHERE s.tracking_code=? AND p.installment_number=2")
        .bind(&heavy).fetch_one(pool).await.unwrap();
    assert_eq!((amount, state.as_str()), (300, "pending"));
    assert!(done["payment_url"].as_str().unwrap().contains(&reference));
    let stored: (i32, i32) =
        sqlx::query_as("SELECT weight_g,amount_cents FROM dev_shipment WHERE tracking_code=?")
            .bind(&heavy)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(stored, (1500, 590));
    // The reception keeps what the point measured and the customer's agreement.
    let reception: (i32, Option<i32>, Option<String>, bool) = sqlx::query_as(
        "SELECT r.measured_weight_g,r.recalculated_amount_cents,CAST(r.customer_decision AS CHAR),
                r.decided_at IS NOT NULL
         FROM dev_shipment_reception r JOIN dev_shipment s ON s.id=r.shipment_id WHERE s.tracking_code=?",
    )
    .bind(&heavy)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(reception, (1500, Some(590), Some("accepted".into()), true));
    // A parcel that matched its quote has no new price and no decision.
    let same_reception: (Option<i32>, Option<String>) = sqlx::query_as(
        "SELECT r.recalculated_amount_cents,CAST(r.customer_decision AS CHAR)
         FROM dev_shipment_reception r JOIN dev_shipment s ON s.id=r.shipment_id WHERE s.tracking_code=?",
    )
    .bind(&same)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(same_reception, (None, None));
    // Paying the difference does not move the shipment again.
    assert_eq!(
        notify(api, &reference, 300, "0000", false).await,
        StatusCode::OK
    );
    assert_eq!(status_of(pool, &heavy).await, "in_warehouse");

    // A lighter parcel is cheaper: no payment, and the refund is reported.
    let light = paid_parcel(api, pool, customer, 2000, true).await;
    let mut agreed = measured(&light, 800);
    agreed["customer_agrees"] = json!(true);
    let (status, done) = call(api, Some(&point), "POST", RECEIVE, Some(agreed)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        (&done["refund_cents"], &done["extra_payment_cents"]),
        (&json!(300), &json!(0))
    );

    // No rate fits what was measured.
    let big = paid_parcel(api, pool, customer, 500, true).await;
    let (status, _) = call(
        api,
        Some(&point),
        "POST",
        RECEIVE,
        Some(measured(&big, 9000)),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status_of(pool, &big).await, "paid");
}

/// A company registers shipments for itself, paid from the start and without
/// a Redsys payment, and prints their labels (issue 591).
async fn companies_register_shipments_billed_by_invoice(
    api: &Router,
    pool: &MySqlPool,
    jwt: &Jwt,
    individual: &str,
) {
    const SHIPMENTS: &str = "/api/v1/account/shipments";
    let customer = |id| {
        jwt.issue_for(id, Purpose::Access, AccountKind::Customer)
            .unwrap()
    };
    let (nexo, brisa, closed) = (customer(101), customer(102), customer(103));
    let unapproved = customer(104);
    let staff = jwt.issue(3, Purpose::Access).unwrap();
    let mut input = request(1);
    // Their parcels are collected at their premises (#588).
    input.as_object_mut().unwrap().remove("drop_off_point_id");
    input["collect_at_sender"] = json!(true);
    input["sender_postal_code"] = json!("29004");
    input["sender_city"] = json!("Málaga");
    let payments = count(pool, "dev_payment").await;
    let shipments = count(pool, "dev_shipment").await;

    // Only active companies that administration has approved.
    let (status, _) = call(api, None, "POST", SHIPMENTS, Some(input.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for token in [individual, &closed, &unapproved, &staff] {
        let (status, _) = call(api, Some(token), "POST", SHIPMENTS, Some(input.clone())).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    // Never for another customer, nor for its own ID: the field is unknown.
    for id in [110, 120] {
        let mut named = input.clone();
        named["customer_id"] = json!(id);
        let (status, _) = call(api, Some(&nexo), "POST", SHIPMENTS, Some(named)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let mut incomplete = input.clone();
    incomplete["recipient_postal_code"] = json!("29");
    let (status, _) = call(api, Some(&nexo), "POST", SHIPMENTS, Some(incomplete)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut heavy = input.clone();
    heavy["weight_grams"] = json!(9000);
    let (status, body) = call(api, Some(&nexo), "POST", SHIPMENTS, Some(heavy)).await;
    assert_eq!(
        (status, &body["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("NO_APPLICABLE_RATE")
        )
    );
    assert_eq!(count(pool, "dev_shipment").await, shipments);

    let (status, created) = call(api, Some(&nexo), "POST", SHIPMENTS, Some(input)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["tracking_code"].as_str().unwrap();
    assert_eq!(
        created,
        json!({"tracking_code": code, "status": "paid", "amount_cents": 290})
    );
    assert_eq!(status_of(pool, code).await, "paid");
    assert_eq!(count(pool, "dev_payment").await, payments);
    let collected: bool =
        sqlx::query_scalar("SELECT collect_at_sender FROM dev_shipment WHERE tracking_code=?")
            .bind(code)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(collected);
    let stored: (i32, Option<i32>, Option<String>) = sqlx::query_as(
        "SELECT customer_id,created_by,recipient_email FROM dev_shipment WHERE tracking_code=?",
    )
    .bind(code)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        (110, Some(101), Some("recipient@amason.test".into()))
    );
    let history: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT CAST(h.status AS CHAR),h.comment FROM dev_shipment_status_history h
         JOIN dev_shipment s ON s.id=h.shipment_id WHERE s.tracking_code=? ORDER BY h.sequence",
    )
    .bind(code)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        [
            ("registered".to_owned(), None),
            ("paid".to_owned(), Some("Billed by invoice".to_owned()))
        ]
    );

    // It is in the company's own list, already paid and without a receipt.
    let (_, mine) = call(api, Some(&nexo), "GET", SHIPMENTS, None).await;
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["status"], "paid");
    assert_eq!(mine[0]["prepaid"], false);

    // The label is for its owner only.
    let label = format!("{SHIPMENTS}/{code}/label");
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .uri(&label)
                .header("authorization", format!("Bearer {nexo}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let page = to_bytes(response.into_body(), 262144).await.unwrap();
    let page = std::str::from_utf8(&page).unwrap();
    assert!(page.contains("<svg") && page.contains(code));
    for (token, expected) in [
        (Some(brisa.as_str()), StatusCode::NOT_FOUND),
        (Some(individual), StatusCode::FORBIDDEN),
        (Some(closed.as_str()), StatusCode::FORBIDDEN),
        (None, StatusCode::UNAUTHORIZED),
    ] {
        let (status, _) = call(api, token, "GET", &label, None).await;
        assert_eq!(status, expected);
    }
}
