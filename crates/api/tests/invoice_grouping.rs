//! One invoice for several delivery notes of the same customer (PED-02).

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
async fn an_invoice_groups_the_delivery_notes_of_one_customer() {
    let url = std::env::var("ORDERS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new().connect(&url).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_orders_test");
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
           address VARCHAR(200), city VARCHAR(80), max_installments TINYINT NOT NULL DEFAULT 1, active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_customer VALUES (1,'B12345678','Ferreteria Nunez','Calle Larios 1','Malaga',2,1),
           (2,'B00000000','Other shop','Calle Mayor 2','Malaga',1,1);
         CREATE TABLE dev_setting (setting_key VARCHAR(80) PRIMARY KEY,setting_value VARCHAR(500) NOT NULL,description VARCHAR(255),updated_by INT,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);
         CREATE TABLE dev_invoice (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE, customer_id INT NOT NULL,
           issue_date DATE NOT NULL, due_date DATE NOT NULL, base_cents INT NOT NULL, tax_cents INT NOT NULL,
           total_cents INT AS (base_cents + tax_cents), installments TINYINT NOT NULL DEFAULT 1, voided TINYINT(1) NOT NULL DEFAULT 0,
           issued_by INT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           FOREIGN KEY (customer_id) REFERENCES dev_customer(id));
         CREATE TABLE dev_payment (id INT PRIMARY KEY AUTO_INCREMENT, invoice_id INT, status VARCHAR(10), amount_cents INT);
         CREATE VIEW dev_v_invoice AS SELECT i.*, CASE WHEN i.voided=1 THEN 'voided'
           WHEN COALESCE((SELECT SUM(p.amount_cents) FROM dev_payment p WHERE p.invoice_id=i.id AND p.status='collected'),0) >= i.total_cents THEN 'paid'
           WHEN i.due_date < CURRENT_DATE THEN 'overdue' ELSE 'pending' END AS status FROM dev_invoice i;
         CREATE TABLE dev_product (id INT PRIMARY KEY AUTO_INCREMENT, name VARCHAR(150) NOT NULL, price_cents INT,
           vat_rate DECIMAL(5,2) NOT NULL DEFAULT 21.00, active TINYINT(1) NOT NULL DEFAULT 1);
         INSERT INTO dev_product VALUES (1,'Screws',1000,21.00,1),(2,'Book',500,4.00,1),(3,'No price',NULL,21.00,1),(4,'Retired',100,21.00,0);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE,
           customer_id INT NOT NULL, order_date DATE NOT NULL, channel ENUM('phone','email','web') NOT NULL,
           status ENUM('registered','in_logistics','delivered','cancelled','returned') NOT NULL DEFAULT 'registered',
           handled_by INT, notes VARCHAR(500), created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, row_version INT NOT NULL DEFAULT 0,
           FOREIGN KEY (customer_id) REFERENCES dev_customer(id), FOREIGN KEY (handled_by) REFERENCES dev_app_user(id),
           CHECK (channel = 'web' or handled_by is not null));
         CREATE TABLE dev_order_line (id INT PRIMARY KEY AUTO_INCREMENT, order_id INT NOT NULL, product_id INT NOT NULL,
           quantity INT NOT NULL, unit_price_cents INT NOT NULL, vat_rate DECIMAL(5,2) NOT NULL, agreement_id INT, payout_id INT,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id), FOREIGN KEY (product_id) REFERENCES dev_product(id),
           CHECK (quantity > 0), CHECK (unit_price_cents >= 0));
         CREATE TABLE dev_delivery_note (id INT PRIMARY KEY AUTO_INCREMENT, number VARCHAR(20) NOT NULL UNIQUE,
           order_id INT NOT NULL UNIQUE, invoice_id INT, delivery_date DATE, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
           FOREIGN KEY (order_id) REFERENCES dev_customer_order(id),
           FOREIGN KEY (invoice_id) REFERENCES dev_invoice(id));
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
         CREATE TABLE dev_audit_log (id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id INT,action VARCHAR(20),entity VARCHAR(50),entity_id BIGINT,data_before LONGTEXT,data_after LONGTEXT,occurred_at DATETIME(3));",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Customer 1: notes 1 and 2 (3 x 10.00 at 21%, 1 x 5.00 at 4%; 2 x 10.00
    // at 21%) and a cancelled order's note 3. Customer 2: note 4.
    sqlx::raw_sql(
        "INSERT INTO dev_customer_order (id,number,customer_id,order_date,channel,status,handled_by) VALUES
           (1,'P-1',1,'2026-12-10','phone','registered',2),(2,'P-2',1,'2026-12-11','phone','registered',2),
           (3,'P-3',1,'2026-12-12','phone','cancelled',2),(4,'P-4',2,'2026-12-12','phone','registered',2);
         INSERT INTO dev_order_line (order_id,product_id,quantity,unit_price_cents,vat_rate) VALUES
           (1,1,3,1000,21.00),(1,2,1,500,4.00),(2,1,2,1000,21.00),(3,1,1,1000,21.00),(4,1,1,1000,21.00);
         INSERT INTO dev_delivery_note (id,number,order_id,delivery_date) VALUES
           (1,'AL-1',1,'2026-12-10'),(2,'AL-2',2,'2026-12-11'),(3,'AL-3',3,'2026-12-12'),(4,'AL-4',4,'2026-12-12');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let root = std::env::temp_dir().join(format!("amason-grouping-{}", Uuid::new_v4()));
    let state = AppState::new(Jwt::new(&[1; 32]).unwrap(), pool.clone()).with_document_root(root);
    let client = app(state.clone());
    let send = |user, method, uri: &str, body: Value| {
        let (client, state, uri) = (client.clone(), state.clone(), uri.to_owned());
        async move { call(&client, &state, user, method, &uri, body).await }
    };

    // Sales (user 2) does not hold billing.issue; administration (3) does.
    let (status, _) = send(
        2,
        "GET",
        "/api/v1/delivery-notes/unbilled?customer_id=1",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, notes) = send(
        3,
        "GET",
        "/api/v1/delivery-notes/unbilled?customer_id=1",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{notes}");
    let numbers: Vec<_> = notes
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["number"].clone())
        .collect();
    assert_eq!(numbers, [json!("AL-1"), json!("AL-2")]);
    // 3 x 10.00 + 21% + 1 x 5.00 + 4% = 36.30 + 5.20.
    assert_eq!(notes[0]["total_cents"], 3630 + 520);

    let request = |ids: Value| {
        json!({"date": "2026-12-18", "due_date": "2027-01-17",
               "customer_id": 1, "delivery_note_ids": ids, "installments": 2})
    };
    for (ids, code) in [
        (json!([1, 4]), "DELIVERY_NOTE_CUSTOMER_MISMATCH"),
        (json!([1, 3]), "ORDER_CANCELLED"),
    ] {
        let (status, error) = send(
            3,
            "POST",
            "/api/v1/invoices/from-delivery-notes",
            request(ids),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["code"], code);
    }
    let (status, _) = send(
        3,
        "POST",
        "/api/v1/invoices/from-delivery-notes",
        request(json!([1, 99])),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mut three = request(json!([1]));
    three["installments"] = json!(3);
    let (status, _) = send(3, "POST", "/api/v1/invoices/from-delivery-notes", three).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, issued) = send(
        3,
        "POST",
        "/api/v1/invoices/from-delivery-notes",
        request(json!([2, 1])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    assert!(issued["csv"].is_object());
    let (base, tax, total, linked): (i32, i32, i32, i64) = sqlx::query_as(
        "SELECT base_cents, tax_cents, total_cents,
                (SELECT COUNT(*) FROM dev_delivery_note WHERE invoice_id = dev_invoice.id)
         FROM dev_invoice WHERE number = 'F26-0000'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (base, tax, total, linked),
        (5500, 1050 + 20, 5500 + 1070, 2)
    );

    let (status, error) = send(
        3,
        "POST",
        "/api/v1/invoices/from-delivery-notes",
        request(json!([1])),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "DELIVERY_NOTE_ALREADY_INVOICED");
    let (_, notes) = send(
        3,
        "GET",
        "/api/v1/delivery-notes/unbilled?customer_id=1",
        Value::Null,
    )
    .await;
    assert_eq!(notes.as_array().unwrap().len(), 0);

    // Pending until paid.
    let (status, list) = send(3, "GET", "/api/v1/invoices?status=pending", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list[0]["number"], "F26-0000");
    assert_eq!(list[0]["delivery_notes"], 2);
    assert_eq!(list[0]["customer_name"], "Ferreteria Nunez");
    sqlx::query(
        "INSERT INTO dev_payment (invoice_id,status,amount_cents) VALUES (1,'collected',6570)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (_, paid) = send(3, "GET", "/api/v1/invoices?status=paid", Value::Null).await;
    assert_eq!(paid.as_array().unwrap().len(), 1);
    let (_, pending) = send(3, "GET", "/api/v1/invoices?status=pending", Value::Null).await;
    assert_eq!(pending.as_array().unwrap().len(), 0);
    let (status, _) = send(3, "GET", "/api/v1/invoices?status=nope", Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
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
