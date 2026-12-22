use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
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

#[tokio::test]
#[ignore = "requires an empty disposable MariaDB database named amason_orders_test"]
async fn orders_add_up_their_lines_and_get_one_delivery_note() {
    let url = std::env::var("ORDERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_orders_test");
    // Sales (10) and administration (20) manage orders; logistics (30) does not.
    sqlx::raw_sql(
        "CREATE TABLE dev_app_user (id INT PRIMARY KEY, email VARCHAR(150), active TINYINT(1), type VARCHAR(20), department_id INT, is_department_head TINYINT(1) NOT NULL DEFAULT 0);
         INSERT INTO dev_app_user VALUES (1,'admin@amason.test',1,'admin',NULL,0),(2,'sales@amason.test',1,'employee',10,0),
           (3,'office@amason.test',1,'employee',20,0),(4,'logistics@amason.test',1,'employee',30,0);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (10,10),(20,20),(30,30);
         CREATE TABLE dev_user_role (user_id INT,role_id INT,PRIMARY KEY (user_id,role_id));
         INSERT INTO dev_user_role VALUES (2,10),(3,20),(4,30);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'orders.manage',NULL),(2,'billing.issue',20);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (10,1),(20,1),(20,2);
         CREATE TABLE dev_customer (id INT PRIMARY KEY AUTO_INCREMENT, tax_id VARCHAR(15) NOT NULL UNIQUE, name VARCHAR(150) NOT NULL,
           active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_customer VALUES (1,'B12345678','Ferreteria Nunez',1),(2,'B00000000','Closed shop',0);
         CREATE TABLE dev_product (id INT PRIMARY KEY AUTO_INCREMENT, name VARCHAR(150) NOT NULL, price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00, active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_product VALUES (1,'Screws',1000,21.00,1),(2,'Book',500,4.00,1),(3,'No price',NULL,21.00,1),(4,'Retired',100,21.00,0);
         CREATE TABLE dev_pickup_point (id INT PRIMARY KEY,name VARCHAR(150),address VARCHAR(200),postal_code CHAR(5),city VARCHAR(80),active TINYINT(1),last_shipment_number INT NOT NULL DEFAULT 0);
         INSERT INTO dev_pickup_point (id,name,address,postal_code,city,active) VALUES (10,'Origin','Origin Street','29001','Malaga',1),(20,'Destination','Destination Street','28001','Madrid',1),(30,'Inactive','Closed','29002','Malaga',0);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE,
           customer_id INT NOT NULL, order_date DATE NOT NULL, channel ENUM('phone','email','web') NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned','in_preparation','prepared','shipped','out_for_delivery','received','problem') NOT NULL DEFAULT 'registered',
           handled_by INT, notes VARCHAR(500),origin_pickup_point_id INT NULL,destination_pickup_point_id INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, row_version INT NOT NULL DEFAULT 0,
           FOREIGN KEY (customer_id) REFERENCES dev_customer(id), FOREIGN KEY (handled_by) REFERENCES dev_app_user(id),
           CHECK (channel = 'web' or handled_by is not null));
         CREATE TABLE dev_order_line (id INT PRIMARY KEY AUTO_INCREMENT, order_id INT NOT NULL, product_id INT NOT NULL,
           quantity INT NOT NULL, unit_price_cents INT NOT NULL, vat_rate DECIMAL(5,2) NOT NULL, agreement_id INT, payout_id INT,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id), FOREIGN KEY (product_id) REFERENCES dev_product(id),
           CHECK (quantity > 0), CHECK (unit_price_cents >= 0));
         CREATE TABLE dev_shipment (id INT PRIMARY KEY AUTO_INCREMENT,order_id INT,tracking_code VARCHAR(20),point_number INT,original_shipment_id INT);
         CREATE TABLE dev_delivery_note (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE,
           order_id INT NOT NULL UNIQUE, invoice_id INT, delivery_date DATE, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id));
         CREATE VIEW dev_v_customer_order AS SELECT o.*, CAST(COALESCE(t.base,0) AS SIGNED) AS base_cents,
           CAST(COALESCE(t.tax,0) AS SIGNED) AS tax_cents, CAST(COALESCE(t.base+t.tax,0) AS SIGNED) AS total_cents
           FROM dev_customer_order o LEFT JOIN (SELECT order_id, SUM(base) AS base, SUM(tax) AS tax FROM
             (SELECT order_id, SUM(quantity*unit_price_cents) AS base, ROUND(SUM(quantity*unit_price_cents)*vat_rate/100,0) AS tax
              FROM dev_order_line GROUP BY order_id, vat_rate) l GROUP BY order_id) t ON t.order_id = o.id;
         CREATE TABLE dev_folder (id INT PRIMARY KEY AUTO_INCREMENT,name VARCHAR(150),parent_folder_id INT,department_id INT,customer_id INT,owner_id INT,created_at DATETIME,drive_owner_id INT,trashed_at DATETIME,trashed_by INT,
           UNIQUE(parent_folder_id,name));
         CREATE TABLE dev_folder_permission (folder_id INT,role_id INT,access_level ENUM('view','edit'),PRIMARY KEY(folder_id,role_id));
         CREATE TABLE dev_document (id INT PRIMARY KEY AUTO_INCREMENT,folder_id INT,name VARCHAR(255),file_path VARCHAR(255),mime_type VARCHAR(100),size_bytes BIGINT,owner_id INT,active TINYINT(1),created_at DATETIME,updated_at DATETIME,trashed_at DATETIME,trashed_by INT,
           FOREIGN KEY(folder_id) REFERENCES dev_folder(id));
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let root = std::env::temp_dir().join(format!("amason-orders-{}", Uuid::new_v4()));
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone()).with_document_root(root);
    let client = app(state.clone());
    let send = |user, method, uri: String, body: Value| {
        let (client, state) = (client.clone(), state.clone());
        async move { call(&client, &state, user, method, &uri, body).await }
    };

    assert_eq!(
        send(4, "GET", "/api/v1/orders".into(), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );

    let order = json!({
        "number": "P-1", "customer_id": 1, "order_date": "2026-12-17", "channel": "phone",
        "origin_pickup_point_id": 10, "destination_pickup_point_id": 20,
        "lines": [{"product_id": 1, "quantity": 3}, {"product_id": 2, "quantity": 1}]
    });
    let (status, created) = send(2, "POST", "/api/v1/orders".into(), order.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["status"], "registered");
    assert_eq!(created["origin_pickup_point_id"], 10);
    assert_eq!(created["destination_pickup_point_id"], 20);
    assert_eq!(created["handled_by"], 2);
    assert_eq!(created["customer"]["name"], "Ferreteria Nunez");
    // VAT is rounded once for each rate: 21% of 30.00 and 4% of 5.00.
    assert_eq!(
        (
            &created["base_cents"],
            &created["tax_cents"],
            &created["total_cents"]
        ),
        (&json!(3500), &json!(650), &json!(4150))
    );
    assert_eq!(created["lines"][1]["unit_price_cents"], 500);
    assert_eq!(created["lines"][1]["vat_rate"], 4.0);
    assert_eq!(created["delivery_note_id"], Value::Null);

    // A price change later does not alter the order already taken.
    sqlx::query("UPDATE dev_product SET price_cents=2000 WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let path = format!("/api/v1/orders/{id}");
    let (_, read) = send(3, "GET", path.clone(), Value::Null).await;
    assert_eq!(read["total_cents"], 4150);

    let refused = [
        (order.clone(), StatusCode::CONFLICT),
        (
            json!({"number": "P-9", "customer_id": 2, "order_date": "2026-12-17", "channel": "email",
                   "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"number": "P-9", "customer_id": 1, "order_date": "2026-12-17", "channel": "web",
                   "lines": [{"product_id": 1, "quantity": 1}, {"product_id": 3, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"number": "P-9", "customer_id": 1, "order_date": "2026-12-17", "channel": "web",
                   "lines": [{"product_id": 4, "quantity": 1}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"number": "P-9", "customer_id": 1, "order_date": "17/12/2026", "channel": "web",
                   "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"number": "P-9", "customer_id": 1, "order_date": "2026-12-17", "channel": "fax",
                   "lines": [{"product_id": 1, "quantity": 1}]}),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (body, expected) in refused {
        assert_eq!(
            send(2, "POST", "/api/v1/orders".into(), body.clone())
                .await
                .0,
            expected,
            "{body}"
        );
    }
    let mut invalid_points = order.clone();
    invalid_points["number"] = json!("P-POINTS");
    invalid_points["destination_pickup_point_id"] = json!(10);
    let (status, error) = send(2, "POST", "/api/v1/orders".into(), invalid_points).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "ORDER_POINTS_EQUAL");
    // A refused order leaves nothing behind.
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM dev_customer_order),(SELECT COUNT(*) FROM dev_order_line)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 2));

    let (status, error) = send(
        3,
        "PATCH",
        path.clone(),
        json!({"destination_pickup_point_id":10}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "ORDER_POINTS_EQUAL");
    let (status, error) = send(
        3,
        "PATCH",
        path.clone(),
        json!({"origin_pickup_point_id":30}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "ORDER_POINT_UNAVAILABLE");
    let changes = json!({"notes": "Call before delivery", "lines": [{"product_id": 1, "quantity": 2}],"destination_pickup_point_id":null});
    let (status, edited) = send(3, "PATCH", path.clone(), changes).await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["notes"], "Call before delivery");
    assert_eq!(edited["origin_pickup_point_id"], 10);
    assert_eq!(edited["destination_pickup_point_id"], Value::Null);
    assert_eq!(edited["lines"].as_array().unwrap().len(), 1);
    assert_eq!(edited["total_cents"], 4840);
    assert_eq!(
        send(3, "PATCH", path.clone(), json!({"customer_id": 2}))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );

    let second = json!({"number": "P-2", "customer_id": 1, "order_date": "2026-12-16", "channel": "email",
                        "lines": [{"product_id": 2, "quantity": 1}]});
    let (_, second) = send(1, "POST", "/api/v1/orders".into(), second).await;
    let second_path = format!("/api/v1/orders/{}", second["id"]);
    let (_, listed) = send(2, "GET", "/api/v1/orders?customer_id=1".into(), Value::Null).await;
    let numbers: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|order| order["number"].as_str().unwrap())
        .collect();
    assert_eq!(numbers, ["P-1", "P-2"]);
    assert_eq!(
        send(2, "GET", "/api/v1/orders?status=lost".into(), Value::Null)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    // Dates: `from` is included and `before` is not (P-1 is of the 17th, P-2 of the 16th).
    let numbers_between = |query: &'static str| async move {
        let (_, listed) = send(2, "GET", format!("/api/v1/orders?{query}"), Value::Null).await;
        listed
            .as_array()
            .unwrap()
            .iter()
            .map(|order| order["number"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers_between("from=2026-12-17").await, ["P-1"]);
    assert_eq!(numbers_between("before=2026-12-17").await, ["P-2"]);
    assert_eq!(
        numbers_between("customer_id=1&from=2026-12-16&before=2026-12-18").await,
        ["P-1", "P-2"]
    );
    assert_eq!(
        send(
            2,
            "GET",
            "/api/v1/orders?from=17-12-2026".into(),
            Value::Null
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    for _ in 0..2 {
        assert_eq!(
            send(2, "DELETE", second_path.clone(), Value::Null).await.0,
            StatusCode::NO_CONTENT
        );
    }
    let (_, cancelled) = send(
        2,
        "GET",
        "/api/v1/orders?status=cancelled".into(),
        Value::Null,
    )
    .await;
    assert_eq!(cancelled[0]["number"], "P-2");
    assert_eq!(
        send(2, "PATCH", second_path, json!({"notes": "Too late"}))
            .await
            .0,
        StatusCode::CONFLICT
    );

    // The delivery note is filled in by hand and names the order it delivers.
    let note = |number: &str, tax_id: &str, order: &Value| {
        json!({
            "number": number, "date": "2026-12-18",
            "customer": {"name": "Ferreteria Nunez", "tax_id": tax_id, "address": "Calle Mayor 1"},
            "lines": [{"description": "Screws", "quantity": 2}],
            "order_id": order
        })
    };
    let notes = "/api/v1/delivery-notes".to_string();
    assert_eq!(
        send(
            2,
            "POST",
            notes.clone(),
            note("A-1", "B12345678", &json!(id))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            3,
            "POST",
            notes.clone(),
            note("A-1", "B99999999", &json!(id))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(
            3,
            "POST",
            notes.clone(),
            note("A-1", "B12345678", &second["id"])
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, document) = send(
        3,
        "POST",
        notes.clone(),
        note("A-1", "b12345678", &json!(id)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{document}");
    let (status, refused) = send(
        3,
        "POST",
        notes.clone(),
        note("A-2", "B12345678", &json!(id)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], "ORDER_HAS_DELIVERY_NOTE");
    let mut invoice = note("F-1", "B12345678", &json!(id));
    invoice["lines"][0]["unit_price_cents"] = json!(100);
    invoice["tax_rate"] = json!(21);
    assert_eq!(
        send(3, "POST", "/api/v1/invoices".into(), invoice).await.0,
        StatusCode::BAD_REQUEST
    );

    let (_, delivered) = send(2, "GET", path.clone(), Value::Null).await;
    let stored: (i32, String, String) = sqlx::query_as(
        "SELECT id, number, DATE_FORMAT(delivery_date,'%Y-%m-%d') FROM dev_delivery_note WHERE order_id=?",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(delivered["delivery_note_id"], stored.0);
    assert_eq!(
        (stored.1.as_str(), stored.2.as_str()),
        ("A-1", "2026-12-18")
    );
    let (status, locked) = send(2, "PATCH", path.clone(), json!({"notes": "x"})).await;
    assert_eq!(
        (status, &locked["code"]),
        (StatusCode::CONFLICT, &json!("ORDER_LOCKED"))
    );
    assert_eq!(
        send(2, "DELETE", path, Value::Null).await.0,
        StatusCode::CONFLICT
    );

    let entries: Vec<(i32, String, i64)> = sqlx::query_as(
        "SELECT user_id, action, entity_id FROM dev_audit_log WHERE entity='customer_order' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let second_id = second["id"].as_i64().unwrap();
    assert_eq!(
        entries,
        [
            (2, "create".into(), id),
            (3, "update".into(), id),
            (1, "create".into(), second_id),
            (2, "delete".into(), second_id),
        ]
    );
    let issued: String = sqlx::query_scalar(
        "SELECT data_after FROM dev_audit_log WHERE entity='delivery_note' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&issued).unwrap()["order_id"],
        id
    );
}

async fn call(
    client: &Router,
    state: &AppState,
    user: i32,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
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
                .uri(path)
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
