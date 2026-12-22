use std::sync::Arc;

use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
    mail::RecordingTransport,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const MANUAL: &str = "/api/v1/orders/manual";

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_manual_orders_test"]
async fn a_manual_order_ships_invoices_and_mails_the_customer() {
    let url = std::env::var("MANUAL_ORDERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_manual_orders_test");
    // Sales (10) manages orders and has no billing.issue; logistics (30) does not.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150), active TINYINT(1), type VARCHAR(20), department_id INT, is_department_head TINYINT(1) NOT NULL DEFAULT 0,
           name VARCHAR(80), last_name VARCHAR(120), phone VARCHAR(20), updated_at DATETIME);
         INSERT INTO dev_app_user (id,email,active,type,department_id,is_department_head,name,last_name) VALUES
           (2,'sales@amason.test',1,'employee',10,0,NULL,NULL),(4,'logistics@amason.test',1,'employee',30,0,NULL,NULL),
           (50,'shop@customer.test',1,'customer',NULL,0,'Ferreteria','Nunez'),
           (51,'other@customer.test',1,'customer',NULL,0,'Other','Buyer');
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (10,10),(30,30);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY (user_id,role_id));
         INSERT INTO dev_user_role VALUES (2,10),(4,30);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'orders.manage',NULL),(2,'billing.issue',20);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (10,1);
         CREATE TABLE dev_customer (id INT PRIMARY KEY, tax_id VARCHAR(15) NOT NULL UNIQUE, name VARCHAR(150) NOT NULL,
           email VARCHAR(150), phone VARCHAR(20), address VARCHAR(200), postal_code CHAR(5), city VARCHAR(80),
           billing_mode ENUM('immediate','fixed_date') NOT NULL DEFAULT 'immediate', billing_day TINYINT,
           active TINYINT(1) NOT NULL DEFAULT 1, user_id INT UNIQUE, type ENUM('individual','company') NOT NULL DEFAULT 'individual',
           row_version INT NOT NULL DEFAULT 0);
         INSERT INTO dev_customer (id,tax_id,name,email,phone,address,postal_code,city,billing_mode,billing_day,active) VALUES
           (1,'B12345678','Ferreteria Nunez','shop@customer.test','600000000','Calle Mayor 1','29001','Malaga','immediate',NULL,1),
           (2,'B00000000','Closed shop',NULL,NULL,'Calle 2','29001','Malaga','immediate',NULL,0),
           (3,'B22222222','No address',NULL,NULL,NULL,NULL,NULL,'immediate',NULL,1),
           (4,'B33333333','No email',NULL,NULL,'Calle 4','29002','Malaga','immediate',NULL,1);
         UPDATE dev_customer SET user_id=50 WHERE id=1;
         UPDATE dev_customer SET user_id=51 WHERE id=4;
         CREATE TABLE dev_v_invoice (id INT PRIMARY KEY, number VARCHAR(20), customer_id INT, status VARCHAR(7));
         CREATE TABLE dev_product (id INT PRIMARY KEY, name VARCHAR(150) NOT NULL, price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00, weight_g INT, active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_product VALUES (1,'Screws',1000,21.00,400,1),(2,'Book',500,4.00,NULL,1),(4,'Retired',100,21.00,100,0);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),city VARCHAR(80),active TINYINT(1),last_shipment_number INT NOT NULL DEFAULT 0);
         INSERT INTO dev_pickup_point (id,name,address,postal_code,city,active) VALUES (10,'Origin','Origin Street','29001','Malaga',1),(20,'Destination','Destination Street','28001','Madrid',1),(30,'Inactive','Closed','29002','Malaga',0);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE,
           customer_id INT NOT NULL, order_date DATE NOT NULL, channel ENUM('phone','email','web') NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned','in_preparation','prepared','shipped','out_for_delivery','received','problem') NOT NULL DEFAULT 'registered',
           handled_by INT, notes VARCHAR(500),origin_pickup_point_id INT NULL,destination_pickup_point_id INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, row_version INT NOT NULL DEFAULT 0,
           UNIQUE KEY (id,customer_id), FOREIGN KEY (customer_id) REFERENCES dev_customer(id),
           CHECK (channel = 'web' or handled_by is not null));
         CREATE TABLE dev_order_line (id INT PRIMARY KEY AUTO_INCREMENT, order_id INT NOT NULL, product_id INT NOT NULL,
           quantity INT NOT NULL, unit_price_cents INT NOT NULL, vat_rate DECIMAL(5,2) NOT NULL, agreement_id INT, payout_id INT,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id), FOREIGN KEY (product_id) REFERENCES dev_product(id));
         CREATE TABLE dev_delivery_note (id INT PRIMARY KEY AUTO_INCREMENT, order_id INT NOT NULL UNIQUE);
         CREATE VIEW dev_v_customer_order AS SELECT o.*, CAST(COALESCE(t.base,0) AS SIGNED) AS base_cents,
           CAST(COALESCE(t.tax,0) AS SIGNED) AS tax_cents, CAST(COALESCE(t.base+t.tax,0) AS SIGNED) AS total_cents
           FROM dev_customer_order o LEFT JOIN (SELECT order_id, SUM(base) AS base, SUM(tax) AS tax FROM
             (SELECT order_id, SUM(quantity*unit_price_cents) AS base, ROUND(SUM(quantity*unit_price_cents)*vat_rate/100,0) AS tax
              FROM dev_order_line GROUP BY order_id, vat_rate) l GROUP BY order_id) t ON t.order_id = o.id;
         CREATE TABLE dev_rate (id INT PRIMARY KEY,type ENUM('letter','parcel'),name VARCHAR(80),max_weight_g INT,
           max_length_cm SMALLINT,max_width_cm SMALLINT,max_height_cm SMALLINT,price_cents INT,active TINYINT(1));
         INSERT INTO dev_rate VALUES (1,'parcel','Small',1000,25,15,10,290,1),(2,'parcel','Large',3000,70,50,35,590,1);
         CREATE TABLE dev_warehouse (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),
           city VARCHAR(80),active TINYINT(1));
         INSERT INTO dev_warehouse VALUES (2,'amaSon Malaga','Avenida Velazquez 100','29004','Malaga',1);
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,collect_at_sender TINYINT(1) NOT NULL DEFAULT 0,drop_off_pickup_point_id INT NULL,sender_postal_code CHAR(5),sender_city VARCHAR(80),sender_latitude DECIMAL(9,6),sender_longitude DECIMAL(9,6),
           tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT NOT NULL,order_id INT NULL,rate_id INT NOT NULL,sender_name VARCHAR(150),sender_address VARCHAR(200),
           recipient_name VARCHAR(150),recipient_phone VARCHAR(20),recipient_email VARCHAR(150),recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5),recipient_city VARCHAR(80),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,
           height_cm SMALLINT,amount_cents INT,original_shipment_id INT NULL,pickup_point_id INT NULL,point_number INT NULL,created_by INT NULL,
           created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0,
           FOREIGN KEY (order_id,customer_id) REFERENCES dev_customer_order(id,customer_id));
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status VARCHAR(20) NOT NULL,user_id INT NULL,latitude DECIMAL(9,6),longitude DECIMAL(9,6),comment VARCHAR(255),changed_at DATETIME,UNIQUE KEY (shipment_id,sequence));
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,created_at DATETIME,drive_owner_id INT,trashed_at DATETIME,trashed_by INT,
           UNIQUE(parent_folder_id,name));
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,trashed_at DATETIME,trashed_by INT,
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let root = std::env::temp_dir().join(format!("amason-manual-orders-{}", Uuid::new_v4()));
    let transport = Arc::new(RecordingTransport::default());
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone())
        .with_document_root(root)
        .with_mail_transport(transport.clone());
    let client = app(state.clone());
    let place = |user: i32, body: Value| {
        let (client, state) = (client.clone(), state.clone());
        async move { post(&client, &state, user, body).await }
    };

    // The customers to choose from: active ones, by name or tax ID.
    let (status, found) = get(&client, &state, 2, "/api/v1/orders/customers?q=b2").await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(
        found,
        json!([{"id": 3, "name": "No address", "tax_id": "B22222222", "email": null, "can_ship": false}])
    );
    let (_, found) = get(&client, &state, 2, "/api/v1/orders/customers?q=nunez").await;
    assert_eq!(found[0]["can_ship"], true);
    let (_, closed) = get(&client, &state, 2, "/api/v1/orders/customers?q=closed").await;
    assert_eq!(closed, json!([]));
    assert_eq!(
        get(&client, &state, 4, "/api/v1/orders/customers").await.0,
        StatusCode::FORBIDDEN
    );

    let order = json!({
        "customer_id": 1, "channel": "phone", "notes": "Called at 10:00",
        "lines": [{"product_id": 1, "quantity": 2}, {"product_id": 2, "quantity": 1}]
    });
    assert_eq!(place(4, order.clone()).await.0, StatusCode::FORBIDDEN);

    let (status, placed) = place(2, order.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    let number = placed["order"]["number"].as_str().unwrap().to_owned();
    assert!(number.starts_with("M-") && number.len() == 18, "{number}");
    assert_eq!(placed["order"]["status"], "in_logistics");
    assert_eq!(placed["order"]["channel"], "phone");
    assert_eq!(placed["order"]["handled_by"], 2);
    // 2 x 10.00 at 21% and 5.00 at 4%.
    assert_eq!(placed["order"]["total_cents"], 2420 + 520);
    // 800 g goes in the small parcel, 2.90 + 21% VAT.
    assert_eq!(placed["shipment"]["amount_cents"], 290);
    assert_eq!(placed["invoice"]["total_cents"], 2420 + 520 + 351);
    // The invoice takes the next number of the year's series, not the order's.
    let year = chrono::Utc::now().format("%y");
    assert_eq!(
        placed["invoice"]["name"],
        format!("Invoice F{year}-0000.pdf").as_str()
    );
    assert_eq!(placed["invoice_emailed"], true);

    let order_id = placed["order"]["id"].as_i64().unwrap();
    let shipment: (i64, String, String) = sqlx::query_as(
        "SELECT s.order_id, s.recipient_address, h.status FROM dev_shipment s
         JOIN dev_shipment_status_history h ON h.shipment_id = s.id
         ORDER BY h.sequence DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(shipment, (order_id, "Calle Mayor 1".into(), "paid".into()));
    let folder: String = sqlx::query_scalar(
        "SELECT f.name FROM dev_document d JOIN dev_folder f ON f.id = d.folder_id WHERE d.id = ?",
    )
    .bind(placed["invoice"]["document_id"].as_i64().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(folder, "Invoices");
    let invoice_log: String = sqlx::query_scalar(
        "SELECT data_after FROM dev_audit_log WHERE entity = 'invoice' AND user_id = 2",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(invoice_log.contains(&format!("\"order_id\":{order_id}")));

    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, vec!["shop@customer.test".to_owned()]);
    assert_eq!(sent[0].sender, "sales@amason.test");
    assert!(sent[0].subject.contains(&number));
    assert_eq!(sent[0].attachments[0].mime_type, "application/pdf");
    assert!(sent[0].attachments[0].bytes.starts_with(b"%PDF-"));

    // A customer without email still gets the order; the answer says the mail did not go.
    let (status, no_email) = place(
        2,
        json!({"customer_id": 4, "channel": "email", "lines": [{"product_id": 2, "quantity": 1}]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{no_email}");
    assert_eq!(no_email["invoice_emailed"], false);
    assert_eq!(transport.sent().len(), 1);

    for (body, expected) in [
        (
            json!({"customer_id": 2, "channel": "phone", "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"customer_id": 3, "channel": "phone", "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"customer_id": 1, "channel": "phone", "lines": [{"product_id": 4, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"customer_id": 1, "channel": "web", "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"customer_id": 1, "channel": "phone",
                   "lines": [{"product_id": 1, "quantity": 1}, {"product_id": 1, "quantity": 2}]}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, answer) = place(2, body.clone()).await;
        assert_eq!(status, expected, "{body} -> {answer}");
    }
    // Refused orders leave nothing behind.
    let orders: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_customer_order")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders, 2);
    let point_order = json!({"customer_id": 1,"channel":"phone","origin_pickup_point_id":10,"destination_pickup_point_id":20,"lines":[{"product_id":1,"quantity":1}]});
    let (status, placed) = place(2, point_order.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    assert_eq!(placed["order"]["origin_pickup_point_id"], 10);
    assert_eq!(placed["order"]["destination_pickup_point_id"], 20);
    assert_eq!(placed["shipment"]["point_number"], 1);
    assert_eq!(placed["order"]["shipments"][0]["point_number"], 1);
    let stored:(String,String,i32,i32)=sqlx::query_as("SELECT sender_address,recipient_address,pickup_point_id,point_number FROM dev_shipment WHERE order_id=?").bind(placed["order"]["id"].as_i64().unwrap()).fetch_one(&pool).await.unwrap();
    assert!(stored.0.contains("Origin Street"));
    assert_eq!(stored.1, "Destination Street");
    assert_eq!((stored.2, stored.3), (20, 1));
    let (status, next) = place(2, point_order).await;
    assert_eq!(status, StatusCode::CREATED, "{next}");
    assert_eq!(next["shipment"]["point_number"], 2);

    my_account(&client, &state, &pool, order_id).await;
}

/// *My account* (PUB-03) of the customer of the first order, with the invoice
/// that placing it issued.
async fn my_account(client: &Router, state: &AppState, pool: &sqlx::MySqlPool, order_id: i64) {
    let ana = customer_token(state, 50);
    let other = customer_token(state, 51);
    let account = |token: String, method: &'static str, uri: String, body: Value| {
        let client = client.clone();
        async move { as_customer(&client, &token, method, &uri, body).await }
    };
    let read = |token: &str, uri: &str| account(token.into(), "GET", uri.into(), Value::Null);

    let (status, orders) = read(&ana, "/api/v1/account/orders").await;
    assert_eq!(status, StatusCode::OK, "{orders}");
    let orders: Value = serde_json::from_slice(&orders.bytes).unwrap();
    let orders = orders.as_array().unwrap();
    assert_eq!(orders.len(), 3, "{orders:?}");
    let first = orders.last().unwrap();
    assert_eq!(first["id"], order_id);
    assert_eq!(first["channel"], "phone");
    assert_eq!(first["status"], "in_logistics");
    assert_eq!(first["total_cents"], 2420 + 520 + 351);
    assert!(first["tracking_code"].is_string());

    // With deferred fulfilment, the frozen total of an order wins.
    sqlx::raw_sql(&format!(
        "CREATE TABLE dev_store_order_checkout (order_id INT PRIMARY KEY, shipping_cents BIGINT, total_cents BIGINT);
         INSERT INTO dev_store_order_checkout VALUES ({order_id}, 1, 999);"
    ))
    .execute(pool)
    .await
    .unwrap();
    let (_, frozen) = read(&ana, "/api/v1/account/orders").await;
    let frozen: Value = serde_json::from_slice(&frozen.bytes).unwrap();
    assert_eq!(
        frozen.as_array().unwrap().last().unwrap()["total_cents"],
        999
    );

    let (status, invoices) = read(&ana, "/api/v1/account/invoices").await;
    assert_eq!(status, StatusCode::OK, "{invoices}");
    let invoices: Value = serde_json::from_slice(&invoices.bytes).unwrap();
    let invoices = invoices.as_array().unwrap();
    assert_eq!(invoices.len(), 3, "{invoices:?}");
    let invoice = invoices.last().unwrap();
    assert_eq!(invoice["order_id"], order_id);
    assert_eq!(invoice["total_cents"], 2420 + 520 + 351);
    assert_eq!(invoice["status"], Value::Null);
    let pdf = format!("/api/v1/account/invoices/{}/pdf", invoice["id"]);
    let (status, file) = read(&ana, &pdf).await;
    assert_eq!(status, StatusCode::OK);
    assert!(file.bytes.starts_with(b"%PDF-"));

    // An invoice grouped from delivery notes has no order: it is the
    // customer's by its row, which also gives the status.
    sqlx::raw_sql(
        "INSERT INTO dev_document (id,folder_id,name,file_path,mime_type,size_bytes,owner_id,active)
           SELECT 900,folder_id,'Invoice G-1.pdf',UUID(),'application/pdf',1,owner_id,1 FROM dev_document LIMIT 1;
         INSERT INTO dev_audit_log (user_id,action,entity,entity_id,data_after) VALUES
           (2,'create','invoice',900,'{\"number\":\"G-1\",\"date\":\"2026-12-20\",\"due_date\":\"2026-12-30\",\"total_cents\":100}');
         INSERT INTO dev_v_invoice VALUES (1,'G-1',1,'paid');",
    )
    .execute(pool)
    .await
    .unwrap();
    let (_, invoices) = read(&ana, "/api/v1/account/invoices").await;
    let invoices: Value = serde_json::from_slice(&invoices.bytes).unwrap();
    assert_eq!(invoices[0]["number"], "G-1");
    assert_eq!(invoices[0]["status"], "paid");
    assert_eq!(invoices[0]["due_date"], "2026-12-30");

    // Another customer sees none of it and cannot download it.
    let (_, theirs) = read(&other, "/api/v1/account/orders").await;
    let theirs: Value = serde_json::from_slice(&theirs.bytes).unwrap();
    assert!(
        theirs
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["id"] != order_id)
    );
    assert_eq!(read(&other, &pdf).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        read(&other, "/api/v1/account/invoices/900/pdf").await.0,
        StatusCode::NOT_FOUND
    );

    let (status, saved) = account(
        ana.clone(),
        "PUT",
        "/api/v1/account/profile".into(),
        json!({"name": "Ana", "last_name": "Nunez", "phone": "611000000"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (_, profile) = read(&ana, "/api/v1/account/profile").await;
    let profile: Value = serde_json::from_slice(&profile.bytes).unwrap();
    assert_eq!(
        profile,
        json!({"email": "shop@customer.test", "name": "Ana", "last_name": "Nunez",
               "phone": "611000000", "tax_id": "B12345678", "type": "individual"})
    );
    // The customer record followed the account's name, which it held.
    let record: (String, String) =
        sqlx::query_as("SELECT name, phone FROM dev_customer WHERE id = 1")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(record, ("Ana Nunez".into(), "611000000".into()));
    let (status, _) = account(
        ana,
        "PUT",
        "/api/v1/account/profile".into(),
        json!({"name": "Ana", "tax_id": "B99999999"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

fn customer_token(state: &AppState, user: i32) -> String {
    state
        .jwt
        .issue_for(user, Purpose::Access, AccountKind::Customer)
        .unwrap()
}

struct Answer {
    bytes: Vec<u8>,
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.bytes))
    }
}

async fn as_customer(
    client: &Router,
    token: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Answer) {
    let body = if body.is_null() {
        Body::empty()
    } else {
        Body::from(body.to_string())
    };
    let response = client
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap()
        .to_vec();
    (status, Answer { bytes })
}

async fn get(client: &Router, state: &AppState, user: i32, uri: &str) -> (StatusCode, Value) {
    send(client, state, user, "GET", uri, Body::empty()).await
}

async fn post(client: &Router, state: &AppState, user: i32, body: Value) -> (StatusCode, Value) {
    send(
        client,
        state,
        user,
        "POST",
        MANUAL,
        Body::from(body.to_string()),
    )
    .await
}

async fn send(
    client: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    uri: &str,
    body: Body,
) -> (StatusCode, Value) {
    let response = client
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(
                    "authorization",
                    format!("Bearer {}", state.jwt.issue(user, Purpose::Access).unwrap()),
                )
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
