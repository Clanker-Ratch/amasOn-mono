use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;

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
           address VARCHAR(200),postal_code CHAR(5),city VARCHAR(80),active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_collaborator VALUES (1,'Cerámicas del Sur SL','Barro Fino','Calle Barro 1','29002','Málaga',1),
           (2,'Negotiating SL',NULL,NULL,NULL,NULL,1),
           (3,'Books SL',NULL,'Calle Libro 2','29620','Torremolinos',1),
           (4,'Incomplete SL',NULL,NULL,NULL,NULL,1);
         CREATE TABLE dev_sales_agreement (id INT PRIMARY KEY,collaborator_id INT NOT NULL,
           status ENUM('negotiating','agreed','rejected','suspended','terminated') NOT NULL,accepted_sequence INT,end_date DATE);
         INSERT INTO dev_sales_agreement VALUES (1,1,'agreed',1,NULL),(2,2,'negotiating',NULL,NULL),
           (3,3,'agreed',1,NULL),(4,4,'agreed',1,NULL);
         CREATE TABLE dev_sales_negotiation_step (agreement_id INT NOT NULL,sequence INT NOT NULL,start_date DATE NOT NULL,
           PRIMARY KEY (agreement_id,sequence));
         INSERT INTO dev_sales_negotiation_step VALUES (1,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY)),
           (2,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY)),(3,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY)),
           (4,1,DATE_SUB(UTC_DATE(),INTERVAL 30 DAY));
         CREATE TABLE dev_product (id INT PRIMARY KEY,collaborator_id INT,name VARCHAR(150) NOT NULL,price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00,weight_g INT,length_cm SMALLINT,width_cm SMALLINT,height_cm SMALLINT,
           stock INT,active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_product VALUES (1,1,'Mug',1000,21.00,400,10,8,4,4,1),
           (2,3,'Book',500,4.00,NULL,30,20,2,NULL,1),
           (3,1,'Retired',900,21.00,100,NULL,NULL,NULL,5,0),
           (4,2,'Not on sale',900,21.00,100,NULL,NULL,NULL,5,1),
           (5,1,'Anvil',2000,21.00,5000,NULL,NULL,NULL,NULL,1),
           (6,4,'Incomplete seller product',500,21.00,100,NULL,NULL,NULL,5,1);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),city VARCHAR(80),active TINYINT(1),last_shipment_number INT NOT NULL DEFAULT 0);
         INSERT INTO dev_pickup_point (id,name,address,postal_code,city,active) VALUES (10,'Origin','Origin Street','29001','Malaga',1),(20,'Destination','Destination Street','28001','Madrid',1),(30,'Inactive','Closed','29002','Malaga',0);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY AUTO_INCREMENT,number VARCHAR(20) NOT NULL UNIQUE,
           customer_id INT NOT NULL,order_date DATE NOT NULL,channel ENUM('phone','email','web') NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned','in_preparation','prepared','shipped','out_for_delivery','received','problem') NOT NULL DEFAULT 'registered',
           handled_by INT,notes VARCHAR(500),origin_pickup_point_id INT NULL,destination_pickup_point_id INT NULL,created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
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
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,collect_at_sender TINYINT(1) NOT NULL DEFAULT 0,drop_off_pickup_point_id INT NULL,sender_postal_code CHAR(5),sender_city VARCHAR(80),sender_latitude DECIMAL(9,6),sender_longitude DECIMAL(9,6),
           tracking_code VARCHAR(20) UNIQUE,qr_code VARCHAR(64) UNIQUE,
           customer_id INT NOT NULL,order_id INT NULL,rate_id INT NOT NULL,sender_name VARCHAR(150),sender_address VARCHAR(200),
           recipient_name VARCHAR(150),recipient_phone VARCHAR(20),recipient_email VARCHAR(150),recipient_address VARCHAR(200),
           recipient_postal_code CHAR(5),recipient_city VARCHAR(80),destination_latitude DECIMAL(9,6),destination_longitude DECIMAL(9,6),weight_g INT,length_cm SMALLINT,width_cm SMALLINT,
           height_cm SMALLINT,amount_cents INT,original_shipment_id INT NULL,pickup_point_id INT NULL,point_number INT NULL,created_by INT NULL,
           created_at DATETIME,updated_at DATETIME,row_version INT NOT NULL DEFAULT 0,
           FOREIGN KEY (order_id,customer_id) REFERENCES dev_customer_order(id,customer_id));
         CREATE TABLE dev_shipment_status_history (id BIGINT PRIMARY KEY AUTO_INCREMENT,shipment_id INT NOT NULL,sequence INT NOT NULL,
           status VARCHAR(20) NOT NULL,user_id INT NULL,changed_at DATETIME,UNIQUE KEY (shipment_id,sequence));
         CREATE VIEW dev_v_shipment AS SELECT s.*,h.status FROM dev_shipment s LEFT JOIN dev_shipment_status_history h ON h.shipment_id=s.id AND h.sequence=(SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id=s.id);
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
        (cart(&[(1, 1), (6, 1)]), "SELLER_ADDRESS_REQUIRED"),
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

    // Two mugs from one seller and a book from another. The book has no
    // weight, but needs the large rate because of its dimensions.
    let (status, placed) = call(&api, Some(&ana), cart(&[(1, 2), (2, 1)])).await;
    assert_eq!(status, StatusCode::CREATED, "{placed}");
    let order = &placed["order"];
    let first_order_id = order["id"].as_i64().unwrap();
    assert!(order["number"].as_str().unwrap().starts_with("W-"));
    assert_eq!(order["channel"], "web");
    assert_eq!(order["status"], "registered");
    assert_eq!(order["handled_by"], Value::Null);
    assert_eq!(order["customer"]["id"], 10);
    assert_eq!(order["total_cents"], 2420 + 520);
    assert_eq!(order["lines"].as_array().unwrap().len(), 2);
    assert_eq!(placed["shipment"]["amount_cents"], 290);
    assert_eq!(placed["shipments"].as_array().unwrap().len(), 2);
    assert_eq!(placed["shipments"][1]["amount_cents"], 590);
    assert_ne!(
        placed["shipments"][0]["tracking_code"],
        placed["shipments"][1]["tracking_code"]
    );
    // Each parcel's shipping VAT is rounded to cents: 3.51 + 7.14.
    assert_eq!(placed["shipping_cents"], 1065);
    assert_eq!(placed["total_cents"], 2420 + 520 + 1065);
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
            "Barro Fino".into(),
            "Calle Barro 1".into(),
            "Calle Mayor 1".into(),
            800,
            Some(10),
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
    let parcels: Vec<(String, String, String, String, bool, i32, i16, i16, i16, String, String)> = sqlx::query_as(
        "SELECT sender_name,sender_address,sender_postal_code,sender_city,collect_at_sender=1,weight_g,
           length_cm,width_cm,height_cm,tracking_code,qr_code FROM dev_shipment WHERE order_id=? ORDER BY id",
    ).bind(first_order_id).fetch_all(&pool).await.unwrap();
    assert_eq!(parcels.len(), 2);
    assert_eq!(
        (
            parcels[0].0.as_str(),
            parcels[0].1.as_str(),
            parcels[0].2.as_str(),
            parcels[0].3.as_str()
        ),
        ("Barro Fino", "Calle Barro 1", "29002", "Málaga")
    );
    assert_eq!(
        (
            parcels[1].0.as_str(),
            parcels[1].1.as_str(),
            parcels[1].2.as_str(),
            parcels[1].3.as_str()
        ),
        ("Books SL", "Calle Libro 2", "29620", "Torremolinos")
    );
    assert_eq!(
        (
            parcels[0].4,
            parcels[0].5,
            parcels[0].6,
            parcels[0].7,
            parcels[0].8
        ),
        (true, 800, 10, 8, 8)
    );
    assert_eq!(
        (
            parcels[1].4,
            parcels[1].5,
            parcels[1].6,
            parcels[1].7,
            parcels[1].8
        ),
        (true, 1, 30, 20, 2)
    );
    assert_eq!(parcels[0].9, parcels[0].10);
    assert_eq!(parcels[1].9, parcels[1].10);
    assert_ne!(parcels[0].10, parcels[1].10);
    let audited: Vec<(i32, String)> =
        // The employee's refused checkout is in the log as `denied` (#556).
        sqlx::query_as("SELECT user_id,entity FROM dev_audit_log WHERE action <> 'denied' ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        audited,
        [
            (1, "shipment".into()),
            (1, "shipment".into()),
            (1, "customer_order".into())
        ]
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
    // Management can still change an unpaid order without leaving its parcel at the old destination.
    sqlx::raw_sql(
        "ALTER TABLE dev_app_user ADD COLUMN department_id INT NULL;
        INSERT INTO dev_app_user(id,email,active,type) VALUES (4,'admin@amason.test',1,'admin');
        CREATE TABLE dev_role (id INT PRIMARY KEY,department_id INT);
        CREATE TABLE dev_user_role (user_id INT,role_id INT);
        CREATE TABLE dev_permission (id INT PRIMARY KEY,code VARCHAR(80),department_id INT);
        CREATE TABLE dev_role_permission (role_id INT,permission_id INT);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let admin = jwt.issue(4, Purpose::Access).unwrap();
    let path = format!("/api/v1/orders/{first_order_id}");
    let (status, changed) = send(
        &api,
        "PATCH",
        &path,
        Some(&admin),
        json!({"origin_pickup_point_id":10,"destination_pickup_point_id":20}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["shipments"][0]["point_number"], 1);
    assert_eq!(changed["shipments"][1]["point_number"], 2);
    let redirected: Vec<(String,String,Option<i32>,Option<i32>,bool)> = sqlx::query_as("SELECT sender_address,recipient_address,pickup_point_id,drop_off_pickup_point_id,collect_at_sender=1 FROM dev_shipment WHERE order_id=? ORDER BY id").bind(first_order_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        redirected,
        [
            (
                "Calle Barro 1".into(),
                "Destination Street".into(),
                Some(20),
                Some(10),
                false
            ),
            (
                "Calle Libro 2".into(),
                "Destination Street".into(),
                Some(20),
                Some(10),
                false
            )
        ]
    );
    let (status, cleared) = send(
        &api,
        "PATCH",
        &path,
        Some(&admin),
        json!({"origin_pickup_point_id":null,"destination_pickup_point_id":null}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["shipments"][0]["point_number"], Value::Null);
    let recipient: String =
        sqlx::query_scalar("SELECT recipient_address FROM dev_shipment WHERE order_id=?")
            .bind(first_order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(recipient, "Calle Mayor 1");
    let restored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_shipment WHERE order_id=? AND collect_at_sender=1 AND drop_off_pickup_point_id IS NULL AND pickup_point_id IS NULL").bind(first_order_id).fetch_one(&pool).await.unwrap();
    assert_eq!(restored, 2);
}
