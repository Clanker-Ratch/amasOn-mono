use api::{
    AppState, app,
    jwt::{Jwt, Purpose},
    payments::RedsysConfig,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::ZeroPadding};
use des::TdesEde3;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;
use url::Url;

const KEY: [u8; 24] = [7; 24];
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
             UNIQUE (invoice_id, installment_number, active_key)
         );"
    ).execute(&pool).await.unwrap();

    let jwt = Jwt::new(&[1; 32]).unwrap();
    let sales = jwt.issue(1, Purpose::Access).unwrap();
    let logistics = jwt.issue(2, Purpose::Access).unwrap();
    let accounting = jwt.issue(3, Purpose::Access).unwrap();
    let config = RedsysConfig::new(
        "999123456",
        "1",
        &STANDARD.encode(KEY),
        "https://example.test",
    )
    .unwrap();
    let router = app(AppState::new(jwt, pool.clone()).with_redsys(Some(config)));
    assert_eq!(
        call(&router, "POST", INVOICE, None, "").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&router, "POST", INVOICE, Some(&logistics), "")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let (a, b) = tokio::join!(
        call(&router, "POST", INVOICE, Some(&sales), ""),
        call(&router, "POST", INVOICE, Some(&sales), ""),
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
        call(&router, "POST", INVOICE, Some(&sales), "")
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
            Some(&sales),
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
            Some(&sales),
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
            Some(&accounting),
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
}

fn signed_response(reference: &str, amount: i32, response: &str, tampered: bool) -> String {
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
    format!(
        "Ds_SignatureVersion=HMAC_SHA256_V1&Ds_MerchantParameters={params}&Ds_Signature={}",
        URL_SAFE_NO_PAD.encode(signature)
    )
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
