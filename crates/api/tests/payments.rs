use api::{
    AppState, app,
    jwt::{AccountKind, Jwt, Purpose},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
use tower::ServiceExt;
use url::Url;

#[path = "fixtures/redsys.rs"]
mod redsys_fixture;
use redsys_fixture::signed_response;
const INVOICE: &str = "/api/v1/invoices/1/payment-link";
const CALLBACK: &str = "/api/v1/payments/redsys/notification";

#[tokio::test]
#[ignore = "requires an empty, disposable amason_payments_test database"]
async fn invoice_payment_is_collected_only_after_a_matching_signed_notification() {
    let database_url = std::env::var("PAYMENTS_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new()
        .connect(&database_url)
        .await
        .unwrap();
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "amason_payments_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_department (id INT PRIMARY KEY, name VARCHAR(40));
         INSERT INTO dev_department VALUES (10,'Comercial'),(20,'Logística'),(30,'Administración');
         CREATE TABLE dev_app_user (id INT PRIMARY KEY, active TINYINT(1), type VARCHAR(20), department_id INT);
         INSERT INTO dev_app_user VALUES (1,1,'employee',10),(2,1,'employee',20),(3,1,'employee',30);
         CREATE TABLE dev_invoice (id INT PRIMARY KEY, total_cents INT, voided TINYINT(1),
             installments TINYINT NOT NULL DEFAULT 1);
         INSERT INTO dev_invoice (id,total_cents,voided) VALUES (1,100,0);
         CREATE TABLE dev_payment (
             id INT PRIMARY KEY AUTO_INCREMENT, invoice_id INT, shipment_id INT, amount_cents INT,
             method VARCHAR(14), installment_number TINYINT, status VARCHAR(10) DEFAULT 'pending',
             redsys_reference VARCHAR(40), paid_at DATETIME, recorded_by INT,
             active_key TINYINT GENERATED ALWAYS AS (if(status in ('pending','collected'),1,NULL)),
             UNIQUE KEY dev_uq_payment_redsys_reference (redsys_reference),
             UNIQUE (invoice_id, installment_number, active_key),
             CONSTRAINT dev_payment_chk1 CHECK (invoice_id IS NULL <> (shipment_id IS NULL))
         );"
    ).execute(&pool).await.unwrap();

    let jwt = Jwt::new(&[1; 32]).unwrap();
    // Only Administration sends payment links; sales and accounting are part
    // of it, so an employee of any other department is refused.
    let other_department = jwt.issue(1, Purpose::Access).unwrap();
    let logistics = jwt.issue(2, Purpose::Access).unwrap();
    let administration = jwt.issue(3, Purpose::Access).unwrap();
    let customer = jwt
        .issue_for(4, Purpose::Access, AccountKind::Customer)
        .unwrap();
    let other = jwt
        .issue_for(5, Purpose::Access, AccountKind::Customer)
        .unwrap();
    let config = redsys_fixture::config();
    let router = app(AppState::new(jwt, pool.clone()).with_redsys(Some(config)));
    assert_eq!(
        call(&router, "POST", INVOICE, None, "").await.status(),
        StatusCode::UNAUTHORIZED
    );
    for refused in [&logistics, &other_department] {
        assert_eq!(
            call(&router, "POST", INVOICE, Some(refused), "")
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let (a, b) = tokio::join!(
        call(&router, "POST", INVOICE, Some(&administration), ""),
        call(&router, "POST", INVOICE, Some(&administration), ""),
    );
    let link = payment_link(a).await;
    assert_eq!(link, payment_link(b).await);
    let url = Url::parse(&link).unwrap();
    let reference = url.path().rsplit('/').next().unwrap();
    let path = format!("{}?{}", url.path(), url.query().unwrap());
    assert_eq!(
        call(&router, "GET", url.path(), None, "").await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &router,
            "GET",
            &format!("{}?proof=bad", url.path()),
            None,
            ""
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let page = call(&router, "GET", &path, None, "").await;
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 16_384).await.unwrap();
    assert!(
        std::str::from_utf8(&page)
            .unwrap()
            .contains("https://sis-t.redsys.es:25443/sis/realizarPago")
    );

    assert_eq!(
        call(
            &router,
            "POST",
            CALLBACK,
            None,
            &signed_response(reference, 200, "0000", false)
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &router,
            "POST",
            CALLBACK,
            None,
            &signed_response(reference, 100, "0000", true)
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let status: String = sqlx::query_scalar("SELECT status FROM dev_payment")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");

    let response = signed_response(reference, 100, "0000", false);
    for _ in 0..2 {
        assert_eq!(
            call(&router, "POST", CALLBACK, None, &response)
                .await
                .status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        call(
            &router,
            "POST",
            CALLBACK,
            None,
            &signed_response(reference, 100, "0190", false)
        )
        .await
        .status(),
        StatusCode::OK
    );
    let result: (String, bool) =
        sqlx::query_as("SELECT status, paid_at IS NOT NULL FROM dev_payment")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(result, ("collected".into(), true));
    assert_eq!(
        call(&router, "POST", INVOICE, Some(&administration), "")
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(&router, "GET", &path, None, "").await.status(),
        StatusCode::NOT_FOUND
    );

    sqlx::raw_sql(
        "INSERT INTO dev_invoice VALUES (2,100,0,1),(3,100,0,2),(4,100,0,1);
         INSERT INTO dev_payment (invoice_id,amount_cents,method,installment_number,status,paid_at)
         VALUES (2,40,'cash',1,'collected',UTC_TIMESTAMP()),(3,40,'cash',1,'collected',UTC_TIMESTAMP());
         INSERT INTO dev_payment (invoice_id,amount_cents,method,installment_number,status,redsys_reference)
         VALUES (1,100,'redsys',1,'failed','111111111111');
         CREATE TRIGGER check_fixture_payment BEFORE INSERT ON dev_payment
         FOR EACH ROW BEGIN
           IF NEW.installment_number > (SELECT installments FROM dev_invoice WHERE id=NEW.invoice_id) THEN
             SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='The invoice does not have that instalment';
           END IF;
           IF NEW.invoice_id=4 AND @invoice_reference_collision IS NULL THEN
             SET @invoice_reference_collision=1;
             SET NEW.redsys_reference='111111111111';
           END IF;
         END;",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        call(
            &router,
            "POST",
            "/api/v1/invoices/2/payment-link",
            Some(&administration),
            ""
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &router,
            "POST",
            "/api/v1/invoices/3/payment-link",
            Some(&administration),
            ""
        )
        .await
        .status(),
        StatusCode::OK
    );
    let pending: (i32, i8) = sqlx::query_as(
        "SELECT amount_cents, installment_number FROM dev_payment WHERE invoice_id=3 AND status='pending'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending, (60, 2));
    let link = payment_link(
        call(
            &router,
            "POST",
            "/api/v1/invoices/4/payment-link",
            Some(&administration),
            "",
        )
        .await,
    )
    .await;
    let reference: String =
        sqlx::query_scalar("SELECT redsys_reference FROM dev_payment WHERE invoice_id=4")
            .fetch_one(&pool)
            .await
            .expect("the retry should save the payment");
    assert_ne!(reference, "111111111111");
    assert!(link.contains(&reference));
    check_store_order_payment(&router, &pool, &customer, &other).await;
}

async fn check_store_order_payment(router: &Router, pool: &MySqlPool, customer: &str, other: &str) {
    sqlx::raw_sql(
        "INSERT INTO dev_app_user VALUES (4,1,'customer',NULL),(5,1,'customer',NULL);
         CREATE TABLE dev_customer (id INT PRIMARY KEY, user_id INT, active TINYINT);
         INSERT INTO dev_customer VALUES (10,4,1),(20,5,1);
         CREATE TABLE dev_customer_order (id INT PRIMARY KEY, customer_id INT, number VARCHAR(40), channel VARCHAR(10),
            status VARCHAR(16), total_cents BIGINT, row_version INT DEFAULT 0);
         INSERT INTO dev_customer_order (id,customer_id,number,channel,status,total_cents)
            VALUES (1,10,'W-FIRST','web','registered',120),(2,10,'W-CANCEL','web','registered',120),
                   (3,10,'W-RETRY','web','registered',120),(4,10,'MANUAL','phone','registered',120),
                   (5,10,'W-DEFERRED','web','registered',900);
         CREATE VIEW dev_v_customer_order AS SELECT id,customer_id,number,total_cents,channel,status FROM dev_customer_order;
         CREATE TABLE dev_shipment (id INT PRIMARY KEY, order_id INT, original_shipment_id INT, amount_cents INT, tracking_code VARCHAR(40));
         INSERT INTO dev_shipment VALUES (1,1,NULL,290,'AMS-FIRST'),(2,2,NULL,290,'AMS-CANCEL'),
            (3,1,1,500,'AMS-RETURN'),(4,3,NULL,290,'AMS-RETRY');
         CREATE TABLE dev_event (id INT PRIMARY KEY AUTO_INCREMENT, type VARCHAR(64), data JSON,
             actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40), published_at DATETIME(3));",
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::raw_sql(include_str!(
        "../../../docs/database/0009_link_payments_to_store_orders.sql"
    ))
    .execute(pool)
    .await
    .unwrap();

    let order = "/api/v1/store/orders/1";
    assert_eq!(
        call(router, "GET", order, None, "").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(router, "GET", order, Some(other), "").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(router, "GET", "/api/v1/store/orders/4", Some(customer), "")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let receipt = order_receipt(router, order, customer).await;
    assert_eq!(receipt["order"]["number"], "W-FIRST");
    assert_eq!(receipt["order"]["status"], "registered");
    assert_eq!(receipt["shipment"]["tracking_code"], "AMS-FIRST");
    assert_eq!(receipt["shipping_cents"], 351);
    assert_eq!(receipt["total_cents"], 471);
    assert!(receipt["payment_status"].is_null());
    let route = "/api/v1/store/orders/1/payment-link";
    assert_eq!(
        call(router, "POST", route, None, "").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(router, "POST", route, Some(other), "").await.status(),
        StatusCode::NOT_FOUND
    );
    let (a, b) = tokio::join!(
        call(router, "POST", route, Some(customer), ""),
        call(router, "POST", route, Some(customer), ""),
    );
    let link = payment_link(a).await;
    assert_eq!(link, payment_link(b).await);
    let url = Url::parse(&link).unwrap();
    let reference = url.path().rsplit('/').next().unwrap();
    let checkout = format!("{}?{}", url.path(), url.query().unwrap());
    assert_eq!(
        call(router, "GET", &checkout, None, "").await.status(),
        StatusCode::OK
    );
    // The products (1.20) plus shipping with VAT (2.90 + 21% = 3.51); the return is not charged.
    let wrong = signed_response(reference, 120, "0000", false);
    assert_eq!(
        call(router, "POST", CALLBACK, None, &wrong).await.status(),
        StatusCode::BAD_REQUEST
    );
    let pending = order_receipt(router, order, customer).await;
    assert_eq!(pending["payment_status"], "pending");
    assert_eq!(pending["payment_matches_total"], true);
    let approved = signed_response(reference, 471, "0000", false);
    let (a, b) = tokio::join!(
        call(router, "POST", CALLBACK, None, &approved),
        call(router, "POST", CALLBACK, None, &approved),
    );
    assert_eq!((a.status(), b.status()), (StatusCode::OK, StatusCode::OK));
    let (payment_id, order_status, payment_status): (i32, String, String) = sqlx::query_as(
        "SELECT p.id,o.status,p.status FROM dev_payment p
         JOIN dev_customer_order o ON o.id=p.order_id WHERE p.order_id=1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        (order_status.as_str(), payment_status.as_str()),
        ("in_logistics", "collected")
    );
    let paid = order_receipt(router, order, customer).await;
    assert_eq!(paid["payment_status"], "collected");
    assert_eq!(paid["payment_matches_total"], true);
    assert_eq!(paid["order"]["status"], "in_logistics");
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT CAST(data AS CHAR) FROM dev_event
         WHERE type='payment.confirmed' AND source='public-api' AND published_at IS NULL",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        serde_json::from_str::<Value>(&events[0]).unwrap(),
        json!({
            "order_id":1,"payment_id":payment_id,"amount_cents":471
        })
    );

    let link = payment_link(
        call(
            router,
            "POST",
            "/api/v1/store/orders/2/payment-link",
            Some(customer),
            "",
        )
        .await,
    )
    .await;
    let url = Url::parse(&link).unwrap();
    let reference = url.path().rsplit('/').next().unwrap();
    sqlx::query("UPDATE dev_customer_order SET status='cancelled' WHERE id=2")
        .execute(pool)
        .await
        .unwrap();
    let checkout = format!("{}?{}", url.path(), url.query().unwrap());
    assert_eq!(
        call(router, "GET", &checkout, None, "").await.status(),
        StatusCode::CONFLICT
    );
    let approved = signed_response(reference, 471, "0000", false);
    assert_eq!(
        call(router, "POST", CALLBACK, None, &approved)
            .await
            .status(),
        StatusCode::OK
    );
    let (order_status, payment_status): (String, String) = sqlx::query_as(
        "SELECT o.status,p.status FROM dev_payment p
         JOIN dev_customer_order o ON o.id=p.order_id WHERE p.order_id=2",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        (order_status.as_str(), payment_status.as_str()),
        ("cancelled", "collected")
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_event")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 1);

    // A declined payment can be retried on the same persisted order. The
    // second payment becomes the active attempt and the signed callback confirms it.
    let retry = "/api/v1/store/orders/3";
    let retry_link = format!("{retry}/payment-link");
    let first = payment_link(call(router, "POST", &retry_link, Some(customer), "").await).await;
    let url = Url::parse(&first).unwrap();
    let declined = signed_response(url.path().rsplit('/').next().unwrap(), 471, "0190", false);
    assert_eq!(
        call(router, "POST", CALLBACK, None, &declined)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        order_receipt(router, retry, customer).await["payment_status"],
        "failed"
    );
    let second = payment_link(call(router, "POST", &retry_link, Some(customer), "").await).await;
    assert_ne!(first, second);
    assert_eq!(
        order_receipt(router, retry, customer).await["payment_status"],
        "pending"
    );
    let url = Url::parse(&second).unwrap();
    let approved = signed_response(url.path().rsplit('/').next().unwrap(), 471, "0000", false);
    assert_eq!(
        call(router, "POST", CALLBACK, None, &approved)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        order_receipt(router, retry, customer).await["payment_status"],
        "collected"
    );

    // A later order change cannot make a collected amount look like payment of the new total.
    sqlx::query("UPDATE dev_customer_order SET total_cents=121 WHERE id=1")
        .execute(pool)
        .await
        .unwrap();
    let changed = order_receipt(router, order, customer).await;
    assert_eq!(changed["payment_status"], "collected");
    assert_eq!(changed["payment_matches_total"], false);

    // A future deferred checkout can be read before there is a shipment; the
    // already registered legacy orders still use the shipment when no snapshot exists.
    sqlx::raw_sql(
        "CREATE TABLE dev_product (id INT PRIMARY KEY, stock INT);
         INSERT INTO dev_product VALUES (1,1);
         INSERT INTO dev_customer_order (id,customer_id,channel,status,total_cents)
            VALUES (6,10,'web','registered',120),(7,10,'web','registered',120);",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../docs/database/0025_add_store_fulfilment.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "INSERT INTO dev_store_order_checkout (order_id,total_cents,shipping_cents,reserved_stock,expires_at)
         VALUES (6,471,351,'[[1,2]]',TIMESTAMPADD(MINUTE,30,UTC_TIMESTAMP())),
                (7,471,351,'[[1,1]]',TIMESTAMPADD(MINUTE,30,UTC_TIMESTAMP()));",
    )
    .execute(pool)
    .await
    .unwrap();
    for (id, result) in [(6, "0000"), (7, "0190")] {
        let link = payment_link(
            call(
                router,
                "POST",
                &format!("/api/v1/store/orders/{id}/payment-link"),
                Some(customer),
                "",
            )
            .await,
        )
        .await;
        let url = Url::parse(&link).unwrap();
        let reference = url.path().rsplit('/').next().unwrap();
        let checkout = format!("{}?{}", url.path(), url.query().unwrap());
        assert_eq!(
            call(router, "GET", &checkout, None, "").await.status(),
            StatusCode::OK
        );
        let wrong = signed_response(reference, 120, result, false);
        assert_eq!(
            call(router, "POST", CALLBACK, None, &wrong).await.status(),
            StatusCode::BAD_REQUEST
        );
        let notification = signed_response(reference, 471, result, false);
        for _ in 0..2 {
            assert_eq!(
                call(router, "POST", CALLBACK, None, &notification)
                    .await
                    .status(),
                StatusCode::OK
            );
        }
    }
    let rows: Vec<(i32, String)> =
        sqlx::query_as("SELECT id,status FROM dev_customer_order WHERE id IN (6,7) ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(rows, [(6, "in_logistics".into()), (7, "cancelled".into())]);
    let stock: i32 = sqlx::query_scalar("SELECT stock FROM dev_product WHERE id=1")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(stock, 2);
    let deferred: String = sqlx::query_scalar(
        "SELECT CAST(data AS CHAR) FROM dev_event WHERE type='payment.confirmed' AND JSON_VALUE(data,'$.order_id')=6",
    ).fetch_one(pool).await.unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&deferred).unwrap()["shipment_pending"],
        true
    );

    sqlx::raw_sql(
        "INSERT INTO dev_store_order_checkout (order_id,total_cents,shipping_cents,reserved_stock,expires_at)
         VALUES (5,471,351,'[]',TIMESTAMPADD(MINUTE,30,UTC_TIMESTAMP()));",
    )
    .execute(pool)
    .await
    .unwrap();
    let deferred = order_receipt(router, "/api/v1/store/orders/5", customer).await;
    assert!(deferred["shipment"].is_null());
    assert_eq!(deferred["shipping_cents"], 351);
    assert_eq!(deferred["total_cents"], 471);
    assert_eq!(deferred["order"]["total_cents"], 120);
    assert_eq!(
        order_receipt(router, retry, customer).await["shipping_cents"],
        351
    );
}

async fn order_receipt(router: &Router, path: &str, customer: &str) -> Value {
    let response = call(router, "GET", path, Some(customer), "").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    let data = to_bytes(response.into_body(), 4096).await.unwrap();
    serde_json::from_slice(&data).unwrap()
}

async fn call(
    router: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> Response {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/x-www-form-urlencoded");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    router
        .clone()
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
}

async fn payment_link(response: Response) -> String {
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let data: Value = serde_json::from_slice(&body).unwrap();
    data["url"].as_str().unwrap().into()
}
