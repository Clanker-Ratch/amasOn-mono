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
    jetstream::{Broker, Environment},
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;
use url::Url;

#[path = "fixtures/redsys.rs"]
mod redsys_fixture;

const ORDERS: &str = "/api/v1/store/orders";
const ADDRESS: &str = "/api/v1/account/address";

async fn setup() -> MySqlPool {
    let url = std::env::var("STORE_ORDERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database, "amason_store_orders_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY,email VARCHAR(150),active TINYINT(1),type VARCHAR(20));
         INSERT INTO dev_app_user VALUES (1,'ana@customer.test',1,'customer'),(2,'bea@customer.test',1,'customer'),
           (3,'staff@amason.test',1,'employee');
         CREATE TABLE dev_customer (id INT PRIMARY KEY,user_id INT NULL,name VARCHAR(150) NOT NULL,email VARCHAR(150),
           phone VARCHAR(20),address VARCHAR(200),postal_code CHAR(5),city VARCHAR(80),active TINYINT(1),
           latitude DECIMAL(9,6),longitude DECIMAL(9,6),row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_customer VALUES (10,1,'Ana','ana@customer.test','600000000','Calle Mayor 1','29001','Málaga',1,36.72,-4.42,0),
           (20,2,'Bea',NULL,NULL,'Calle Sin Número',NULL,NULL,1,36.7,-4.4,0);
         CREATE TABLE dev_collaborator (id INT PRIMARY KEY,legal_name VARCHAR(150) NOT NULL,trade_name VARCHAR(150),
           active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_collaborator VALUES (1,'Cerámicas del Sur SL','Barro Fino',1),(2,'Negotiating SL',NULL,1);
         CREATE TABLE dev_sales_agreement (id INT PRIMARY KEY,collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,accepted_sequence INT,end_date DATE);
         INSERT INTO dev_sales_agreement VALUES (1,1,'agreed',1,NULL),(2,2,'negotiating',NULL,NULL);
         CREATE TABLE dev_sales_negotiation_step (agreement_id INT NOT NULL,sequence INT NOT NULL,start_date DATE NOT NULL,
           PRIMARY KEY (agreement_id,sequence));
         INSERT INTO dev_sales_negotiation_step VALUES (1,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY)),
           (2,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY));
         CREATE TABLE dev_product (id INT PRIMARY KEY,collaborator_id INT,name VARCHAR(150) NOT NULL,price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00,weight_g INT,stock INT,active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_product VALUES (1,1,'Mug',1000,21.00,400,4,1),(2,1,'Book',500,4.00,NULL,NULL,1),
           (3,1,'Retired',900,21.00,100,5,0),(4,2,'Not on sale',900,21.00,100,5,1),(5,1,'Anvil',2000,21.00,5000,NULL,1);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY AUTO_INCREMENT,number VARCHAR(20) NOT NULL UNIQUE,
           customer_id INT NOT NULL,order_date DATE NOT NULL,channel ENUM('phone','email','web') NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned') NOT NULL DEFAULT 'registered',
           handled_by INT,notes VARCHAR(500),created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,row_version INT NOT NULL DEFAULT 0,
           UNIQUE KEY (id,customer_id),CHECK (channel = 'web' or handled_by is not null));
         CREATE TABLE dev_order_line (id INT PRIMARY KEY AUTO_INCREMENT,order_id INT NOT NULL,product_id INT NOT NULL,
           quantity INT NOT NULL,unit_price_cents INT NOT NULL,vat_rate DECIMAL(5,2) NOT NULL,agreement_id INT,payout_id INT,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id));
         CREATE TABLE dev_delivery_note (id INT PRIMARY KEY AUTO_INCREMENT,order_id INT NOT NULL UNIQUE);
         CREATE VIEW dev_v_customer_order AS SELECT o.*,CAST(COALESCE(t.base,0) AS SIGNED) AS base_cents,
           CAST(COALESCE(t.tax,0) AS SIGNED) AS tax_cents,CAST(COALESCE(t.base+t.tax,0) AS SIGNED) AS total_cents
           FROM dev_customer_order o LEFT JOIN (SELECT order_id,SUM(base) AS base,SUM(tax) AS tax FROM
             (SELECT order_id,SUM(quantity*unit_price_cents) AS base,ROUND(SUM(quantity*unit_price_cents)*vat_rate/100,0) AS tax
              FROM dev_order_line GROUP BY order_id,vat_rate) l GROUP BY order_id) t ON t.order_id=o.id;
         CREATE TABLE dev_rate (id INT PRIMARY KEY,type ENUM('letter','parcel'),name VARCHAR(80),max_weight_g INT,
           max_length_cm SMALLINT,max_width_cm SMALLINT,max_height_cm SMALLINT,price_cents INT,active TINYINT(1));
         INSERT INTO dev_rate VALUES (1,'parcel','Small',1000,25,15,10,290,1),(2,'parcel','Large',3000,70,50,35,590,1),
           (3,'letter','Envelope',5000,NULL,NULL,NULL,100,1);
         CREATE TABLE dev_warehouse (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),
           city VARCHAR(80),active TINYINT(1));
         INSERT INTO dev_warehouse VALUES (1,'Old warehouse','Calle Vieja 1','29010','Málaga',0),
           (2,'amaSón Málaga','Avenida Velázquez 100','29004','Málaga',1);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT NOT NULL,order_id INT NULL,rate_id INT NOT NULL,sender_name VARCHAR(150),sender_address VARCHAR(200),
           recipient_name VARCHAR(150),recipient_phone VARCHAR(20),recipient_email VARCHAR(150),recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5),recipient_city VARCHAR(80),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,
           height_cm SMALLINT,amount_cents INT,original_shipment_id INT NULL,pickup_point_id INT NULL,created_by INT NULL,
           created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0,
           FOREIGN KEY (order_id,customer_id) REFERENCES dev_customer_order(id,customer_id));
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status VARCHAR(20) NOT NULL,user_id INT NULL,changed_at DATETIME,UNIQUE KEY (shipment_id,sequence));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT NULL,action VARCHAR(20),entity VARCHAR(50),
           entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

async fn call(api: &Router, token: Option<&str>, payload: Value) -> (StatusCode, Value) {
    send(api, "POST", ORDERS, token, payload).await
}

async fn send(
    api: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    payload: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = api
        .clone()
        .oneshot(request.body(Body::from(payload.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 262144).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn cart(lines: &[(i32, i32)]) -> Value {
    json!({"lines": lines.iter().map(|(product_id, quantity)| json!({"product_id": product_id, "quantity": quantity})).collect::<Vec<_>>()})
}

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_store_orders_test"]
async fn a_customer_checks_out_the_cart_into_an_order_with_its_shipment() {
    let pool = setup().await;
    let jwt = Jwt::new(&[1; 32]).unwrap();
    let customer = |user| {
        jwt.issue_for(user, Purpose::Access, AccountKind::Customer)
            .unwrap()
    };
    let api = app(AppState::new(jwt.clone(), pool.clone()));
    let (ana, bea) = (customer(1), customer(2));

    // Buying needs a customer account (PO, December 17).
    assert_eq!(
        call(&api, None, cart(&[(1, 1)])).await.0,
        StatusCode::UNAUTHORIZED
    );
    let staff = jwt.issue(3, Purpose::Access).unwrap();
    assert_eq!(
        call(&api, Some(&staff), cart(&[(1, 1)])).await.0,
        StatusCode::FORBIDDEN
    );

    // Invalid carts change nothing.
    for (payload, code) in [
        (cart(&[]), "INVALID_REQUEST"),
        (cart(&[(1, 0)]), "INVALID_REQUEST"),
        (cart(&[(1, 1), (1, 2)]), "INVALID_REQUEST"),
        (json!({"lines": [], "customer_id": 20}), "INVALID_REQUEST"),
        (cart(&[(3, 1)]), "PRODUCT_UNAVAILABLE"),
        (cart(&[(4, 1)]), "PRODUCT_UNAVAILABLE"),
        (cart(&[(99, 1)]), "PRODUCT_UNAVAILABLE"),
        (cart(&[(1, 5)]), "OUT_OF_STOCK"),
        // 2 × 5 kg weigh more than the largest parcel rate.
        (cart(&[(5, 2)]), "NO_APPLICABLE_RATE"),
    ] {
        let (_, body) = call(&api, Some(&ana), payload).await;
        assert_eq!(body["code"], code, "{body}");
    }
    // Without an address the order cannot be shipped.
    let (status, body) = call(&api, Some(&bea), cart(&[(1, 1)])).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("ADDRESS_REQUIRED"))
    );
    let orders: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_customer_order")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders, 0);

    // 2 mugs (21% VAT) and a book (4% VAT, no weight): 800 g, the small rate.
    let (status, placed) = call(&api, Some(&ana), cart(&[(1, 2), (2, 1)])).await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    let order = &placed["order"];
    assert!(order["number"].as_str().unwrap().starts_with("W-"));
    assert_eq!(order["channel"], "web");
    assert_eq!(order["status"], "registered");
    assert_eq!(order["handled_by"], Value::Null);
    assert_eq!(order["customer"]["id"], 10);
    assert_eq!(order["total_cents"], 2420 + 520);
    assert_eq!(order["lines"].as_array().unwrap().len(), 2);
    assert_eq!(placed["shipment"]["amount_cents"], 290);
    // Shipping carries 21% VAT: 2.90 becomes 3.51.
    assert_eq!(placed["shipping_cents"], 351);
    assert_eq!(placed["total_cents"], 2420 + 520 + 351);
    let code = placed["shipment"]["tracking_code"].as_str().unwrap();

    let shipment: (i32, i32, String, String, String, i32, Option<i16>, i32) = sqlx::query_as(
        "SELECT s.order_id,s.customer_id,s.sender_name,s.sender_address,s.recipient_address,s.weight_g,s.length_cm,s.rate_id
         FROM dev_shipment s WHERE s.tracking_code=?",
    )
    .bind(code)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        shipment,
        (
            order["id"].as_i64().unwrap() as i32,
            10,
            "amaSón Málaga".into(),
            "Avenida Velázquez 100, 29004 Málaga".into(),
            "Calle Mayor 1".into(),
            800,
            None,
            1
        )
    );
    let history: Vec<String> = sqlx::query_scalar(
        "SELECT h.status FROM dev_shipment_status_history h JOIN dev_shipment s ON s.id=h.shipment_id
         WHERE s.tracking_code=?",
    )
    .bind(code)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, ["registered"]);
    let audited: Vec<(i32, String)> =
        sqlx::query_as("SELECT user_id,entity FROM dev_audit_log ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audited,
        [(1, "shipment".into()), (1, "customer_order".into())]
    );

    // The cart asks Bea for her address and then she can buy (issue 516).
    let (status, address) = send(&api, "GET", ADDRESS, Some(&bea), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        address,
        json!({"address": "Calle Sin Número", "postal_code": null, "city": null, "complete": false})
    );
    assert_eq!(
        send(&api, "GET", ADDRESS, Some(&staff), Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&api, "GET", ADDRESS, None, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    for invalid in [
        json!({"address": "Calle Luna 3", "postal_code": "290", "city": "Málaga"}),
        json!({"address": " ", "postal_code": "29002", "city": "Málaga"}),
        json!({"address": "Calle Luna 3", "postal_code": "29002"}),
        json!({"address": "Calle Luna 3", "postal_code": "29002", "city": "Málaga", "customer_id": 10}),
    ] {
        let (status, _) = send(&api, "PUT", ADDRESS, Some(&bea), invalid).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, saved) = send(
        &api,
        "PUT",
        ADDRESS,
        Some(&bea),
        json!({"address": " Calle Luna 3 ", "postal_code": "29002", "city": "Málaga"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        saved,
        json!({"address": "Calle Luna 3", "postal_code": "29002", "city": "Málaga", "complete": true})
    );
    let stored: (Option<String>, Option<f64>, i32) = sqlx::query_as(
        "SELECT postal_code,CAST(latitude AS DOUBLE),row_version FROM dev_customer WHERE id=20",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (Some("29002".into()), None, 1));
    let ana_after: (String, i32) =
        sqlx::query_as("SELECT address,row_version FROM dev_customer WHERE id=10")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ana_after, ("Calle Mayor 1".into(), 0));
    let audited: (i32, String, String) =
        sqlx::query_as("SELECT user_id,action,entity FROM dev_audit_log ORDER BY id DESC LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(audited, (2, "update".into(), "customer".into()));
    let (status, placed) = call(&api, Some(&bea), cart(&[(1, 1)])).await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    sqlx::raw_sql(
        "CREATE TABLE dev_event (id BIGINT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(64), data JSON,
             actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40), published_at DATETIME(3));
         CREATE TABLE dev_payment (id INT PRIMARY KEY AUTO_INCREMENT, invoice_id INT NULL,
             shipment_id INT NULL, order_id INT NULL, amount_cents INT, method VARCHAR(14),
             installment_number TINYINT, status VARCHAR(10) DEFAULT 'pending', redsys_reference VARCHAR(40) UNIQUE,
             paid_at DATETIME, recorded_by INT,
             active_key TINYINT GENERATED ALWAYS AS (if(status in ('pending','collected'),1,NULL)),
             UNIQUE (order_id,active_key));",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../docs/database/0024_add_store_fulfilment.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let mut state =
        AppState::new(jwt.clone(), pool.clone()).with_redsys(Some(redsys_fixture::config()));
    state.events = state.events.with_outbox().with_deferred_checkout();
    let deferred = app(state);
    let (a, b) = tokio::join!(
        call(&deferred, Some(&ana), cart(&[(1, 3)])),
        call(&deferred, Some(&ana), cart(&[(1, 3)])),
    );
    let (placed, rejected) = if a.0 == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(placed.0, StatusCode::CREATED);
    assert_eq!(rejected.1["code"], "OUT_OF_STOCK");
    let order_id = placed.1["order"]["id"].as_i64().unwrap() as i32;
    // Three mugs weigh 1.2 kg and require the large rate.
    let total = 3630 + 714;
    assert_eq!(placed.1["total_cents"], total);
    assert_eq!(placed.1["shipping_cents"], 714);
    assert!(placed.1["shipment"].is_null());
    let stock: i32 = sqlx::query_scalar("SELECT stock FROM dev_product WHERE id=1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stock, 1);
    let (event_id, raw): (i64, String) =
        sqlx::query_as("SELECT id, CAST(data AS CHAR) FROM dev_event WHERE type='order.placed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let order = serde_json::from_value::<DomainEvent>(json!({
        "type":"order.placed", "data":serde_json::from_str::<Value>(&raw).unwrap()
    }))
    .unwrap();
    let link = deferred
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/store/orders/{order_id}/payment-link"))
                .header("authorization", format!("Bearer {ana}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(link.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(link.into_body(), 4096).await.unwrap()).unwrap();
    let url = Url::parse(body["url"].as_str().unwrap()).unwrap();
    let path = format!("{}?{}", url.path(), url.query().unwrap());
    let reference = url.path().rsplit('/').next().unwrap();
    assert_eq!(
        deferred
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let notification = redsys_fixture::signed_response(reference, total, "0000", false);
    for _ in 0..2 {
        let response = deferred
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/payments/redsys/notification")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(notification.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    let status: String = sqlx::query_scalar("SELECT status FROM dev_customer_order WHERE id=?")
        .bind(order_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "in_logistics");
    let (payment_event_id, payment_json): (i64, String) = sqlx::query_as(
        "SELECT id, CAST(data AS CHAR) FROM dev_event WHERE type='payment.confirmed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let payment_event = serde_json::from_value::<DomainEvent>(json!({
        "type":"payment.confirmed", "data":serde_json::from_str::<Value>(&payment_json).unwrap()
    }))
    .unwrap();
    let at = chrono::Utc::now();
    let order_event = StoredEvent {
        id: event_id as u64,
        envelope: EventEnvelope::new(order, None, at),
    };
    // Deliver the actual signed-payment outcome before the order event, then replay.
    let payment = StoredEvent {
        id: payment_event_id as u64,
        envelope: EventEnvelope::new(payment_event, None, at),
    };
    let broker = if let Ok(url) = std::env::var("STORE_ORDERS_TEST_NATS_URL") {
        let broker = Broker::connect(&url, Environment::Dev).await.unwrap();
        shipments_api::fulfilment::start(pool.clone(), broker.clone())
            .await
            .unwrap();
        broker
            .publish(
                payment.id,
                "payment.confirmed",
                serde_json::to_vec(&payment).unwrap(),
            )
            .await
            .unwrap();
        await_fulfilment(&pool, order_id, false).await;
        Some(broker)
    } else {
        shipments_api::fulfilment::apply(&pool, payment.clone())
            .await
            .unwrap();
        None
    };
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_shipment WHERE order_id=?")
        .bind(order_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    if let Some(broker) = broker {
        broker
            .publish(
                order_event.id,
                "order.placed",
                serde_json::to_vec(&order_event).unwrap(),
            )
            .await
            .unwrap();
        await_fulfilment(&pool, order_id, true).await;
    } else {
        shipments_api::fulfilment::apply(&pool, order_event.clone())
            .await
            .unwrap();
    }
    shipments_api::fulfilment::apply(&pool, payment)
        .await
        .unwrap();
    shipments_api::fulfilment::apply(&pool, order_event)
        .await
        .unwrap();
    let shipments: Vec<(i32, i32)> =
        sqlx::query_as("SELECT id,amount_cents FROM dev_shipment WHERE order_id=?")
            .bind(order_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(shipments.len(), 1);
    assert_eq!(shipments[0].1, 590);
    let history: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM dev_shipment_status_history WHERE shipment_id=? ORDER BY sequence",
    )
    .bind(shipments[0].0)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, ["registered", "paid"]);
    let registrations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dev_event WHERE type='shipment.registered'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(registrations, 1);

    // An abandoned checkout releases finite stock even without a payment.
    let (status, abandoned) = call(&deferred, Some(&ana), cart(&[(1, 1)])).await;
    assert_eq!(status, StatusCode::CREATED);
    let abandoned_id = abandoned["order"]["id"].as_i64().unwrap() as i32;
    sqlx::query("UPDATE dev_store_order_checkout SET expires_at=TIMESTAMPADD(SECOND,-1,UTC_TIMESTAMP()) WHERE order_id=?")
        .bind(abandoned_id).execute(&pool).await.unwrap();

    // Redsys does not notify a payment page the customer closes, so a
    // presented payment without an answer is released after the hold.
    sqlx::query("UPDATE dev_product SET stock=stock+1 WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let (status, unpaid) = call(&deferred, Some(&ana), cart(&[(1, 1)])).await;
    assert_eq!(status, StatusCode::CREATED);
    let unpaid_id = unpaid["order"]["id"].as_i64().unwrap() as i32;
    let link = deferred
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/store/orders/{unpaid_id}/payment-link"))
                .header("authorization", format!("Bearer {ana}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(link.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(link.into_body(), 4096).await.unwrap()).unwrap();
    let url = Url::parse(body["url"].as_str().unwrap()).unwrap();
    let checkout = format!("{}?{}", url.path(), url.query().unwrap());
    let open_checkout = || {
        deferred.clone().oneshot(
            Request::builder()
                .uri(&checkout)
                .body(Body::empty())
                .unwrap(),
        )
    };
    assert_eq!(open_checkout().await.unwrap().status(), StatusCode::OK);
    sqlx::query(
        "UPDATE dev_store_order_checkout
         SET submitted_at=TIMESTAMPADD(MINUTE,-61,UTC_TIMESTAMP()),
             expires_at=TIMESTAMPADD(MINUTE,-31,UTC_TIMESTAMP()) WHERE order_id=?",
    )
    .bind(unpaid_id)
    .execute(&pool)
    .await
    .unwrap();
    // Past the hold, the customer cannot be sent to Redsys again.
    assert_eq!(
        open_checkout().await.unwrap().status(),
        StatusCode::CONFLICT
    );

    api::start_stock_reservations(pool.clone(), true)
        .await
        .unwrap();
    let released = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let cancelled: bool = sqlx::query_scalar(
                "SELECT COUNT(*)=2 FROM dev_customer_order WHERE id IN (?,?) AND status='cancelled'",
            )
            .bind(abandoned_id)
            .bind(unpaid_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            if cancelled {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(released.is_ok());
    let stock: i32 = sqlx::query_scalar("SELECT stock FROM dev_product WHERE id=1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stock, 2);
    // The unanswered payment stays pending: a late collected notification is
    // still recorded instead of being lost.
    let pending: String = sqlx::query_scalar("SELECT status FROM dev_payment WHERE order_id=?")
        .bind(unpaid_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pending, "pending");
    // A release may arrive before the corresponding order snapshot.
    let events: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id,type,CAST(data AS CHAR) FROM dev_event
         WHERE JSON_VALUE(data,'$.order_id')=? ORDER BY id DESC",
    )
    .bind(abandoned_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].1, "order.reservation_released");
    for (id, kind, data) in events {
        let event = serde_json::from_value::<DomainEvent>(json!({
            "type":kind, "data":serde_json::from_str::<Value>(&data).unwrap()
        }))
        .unwrap();
        shipments_api::fulfilment::apply(
            &pool,
            StoredEvent {
                id: id as u64,
                envelope: EventEnvelope::new(event, None, chrono::Utc::now()),
            },
        )
        .await
        .unwrap();
    }
    let released: bool = sqlx::query_scalar(
        "SELECT cancelled=1 AND order_snapshot IS NULL AND shipment_id IS NULL
         FROM dev_shipment_fulfilment WHERE order_id=?",
    )
    .bind(abandoned_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(released);
}

async fn await_fulfilment(pool: &MySqlPool, order_id: i32, completed: bool) {
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let ready: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM dev_shipment_fulfilment
                 WHERE order_id=? AND paid_cents IS NOT NULL AND (shipment_id IS NOT NULL)=?)",
            )
            .bind(order_id)
            .bind(completed)
            .fetch_one(pool)
            .await
            .unwrap();
            if ready {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("JetStream fulfilment did not reach the expected stage");
}
