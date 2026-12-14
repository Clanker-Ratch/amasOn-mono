//! Internal mail API (COM-01), driven through the router as a client would.

use api::auth::DEV_USER_HEADER;
use api::jwt::Jwt;
use api::{AppState, app};
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tower::ServiceExt;

const SALES: &str = "sales@amason.com";
const LOGISTICS: &str = "logistics@amason.com";
const ACCOUNTING: &str = "accounting@amason.com";

fn router() -> Router {
    // Mail does not touch the database yet; the pool never connects.
    let database = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    app(AppState::new(Jwt::new(&[5; 32]).unwrap(), database))
}

async fn call(
    router: &Router,
    method: Method,
    uri: &str,
    user: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(user) = user {
        request = request.header(DEV_USER_HEADER, user);
    }
    let request = match body {
        Some(body) => request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();

    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, json)
}

async fn send(router: &Router, from: &str, to: &[&str], subject: &str) -> Value {
    let (status, message) = call(
        router,
        Method::POST,
        "/api/v1/messages",
        Some(from),
        Some(json!({ "to": to, "subject": subject, "body": "Hello" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{message}");
    message
}

#[tokio::test]
async fn sends_a_message_to_several_colleagues() {
    let router = router();

    let message = send(&router, SALES, &[LOGISTICS, ACCOUNTING], "Stock check").await;

    assert_eq!(message["from"], SALES);
    assert_eq!(message["to"], json!([LOGISTICS, ACCOUNTING]));
    assert_eq!(message["subject"], "Stock check");
    assert_eq!(message["body"], "Hello");
    // The sender is not a recipient, so there is no read flag.
    assert!(message.get("read").is_none());
    let sent_at = message["sent_at"].as_str().unwrap();
    assert!(
        sent_at.ends_with("+01:00") || sent_at.ends_with("+02:00"),
        "{sent_at}"
    );

    for recipient in [LOGISTICS, ACCOUNTING] {
        let (status, inbox) = call(
            &router,
            Method::GET,
            "/api/v1/messages",
            Some(recipient),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(inbox.as_array().unwrap().len(), 1);
        assert_eq!(inbox[0]["read"], false);
        // Lists leave the body out.
        assert!(inbox[0].get("body").is_none());
    }
}

#[tokio::test]
async fn inbox_and_sent_folders_hold_the_right_messages() {
    let router = router();
    let first = send(&router, SALES, &[LOGISTICS], "First").await;
    let reply = send(&router, LOGISTICS, &[SALES], "Reply").await;

    let (_, inbox) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=inbox",
        Some(SALES),
        None,
    )
    .await;
    let (_, sent) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;

    assert_eq!(inbox.as_array().unwrap().len(), 1);
    assert_eq!(inbox[0]["id"], reply["id"]);
    assert_eq!(sent.as_array().unwrap().len(), 1);
    assert_eq!(sent[0]["id"], first["id"]);
}

#[tokio::test]
async fn folders_list_the_newest_message_first() {
    let router = router();
    send(&router, SALES, &[LOGISTICS], "Older").await;
    send(&router, SALES, &[LOGISTICS], "Newer").await;

    let (_, inbox) = call(
        &router,
        Method::GET,
        "/api/v1/messages",
        Some(LOGISTICS),
        None,
    )
    .await;

    assert_eq!(inbox[0]["subject"], "Newer");
    assert_eq!(inbox[1]["subject"], "Older");
}

#[tokio::test]
async fn a_recipient_marks_a_message_as_read_and_unread() {
    let router = router();
    let message = send(&router, SALES, &[LOGISTICS, ACCOUNTING], "Read me").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);

    let (status, updated) = call(
        &router,
        Method::PATCH,
        &uri,
        Some(LOGISTICS),
        Some(json!({ "read": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["read"], true);

    // Read state belongs to each recipient.
    let (_, other) = call(&router, Method::GET, &uri, Some(ACCOUNTING), None).await;
    assert_eq!(other["read"], false);

    let (_, unread) = call(
        &router,
        Method::PATCH,
        &uri,
        Some(LOGISTICS),
        Some(json!({ "read": false })),
    )
    .await;
    assert_eq!(unread["read"], false);
}

#[tokio::test]
async fn opening_a_message_does_not_mark_it_read() {
    let router = router();
    let message = send(&router, SALES, &[LOGISTICS], "Open me").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);

    let (status, opened) = call(&router, Method::GET, &uri, Some(LOGISTICS), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(opened["body"], "Hello");
    assert_eq!(opened["read"], false);
}

#[tokio::test]
async fn an_employee_never_sees_other_peoples_messages() {
    let router = router();
    let message = send(&router, SALES, &[LOGISTICS], "Private").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);

    let (_, inbox) = call(
        &router,
        Method::GET,
        "/api/v1/messages",
        Some(ACCOUNTING),
        None,
    )
    .await;
    let (_, sent) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(ACCOUNTING),
        None,
    )
    .await;
    let (get_status, get_body) = call(&router, Method::GET, &uri, Some(ACCOUNTING), None).await;
    let (patch_status, _) = call(
        &router,
        Method::PATCH,
        &uri,
        Some(ACCOUNTING),
        Some(json!({ "read": true })),
    )
    .await;
    let (missing_status, missing_body) = call(
        &router,
        Method::GET,
        "/api/v1/messages/999",
        Some(ACCOUNTING),
        None,
    )
    .await;

    assert_eq!(inbox, json!([]));
    assert_eq!(sent, json!([]));
    assert_eq!(get_status, StatusCode::NOT_FOUND);
    assert_eq!(patch_status, StatusCode::NOT_FOUND);
    // Same answer as a message that does not exist, so ids cannot be probed.
    assert_eq!(missing_status, StatusCode::NOT_FOUND);
    assert_eq!(get_body, missing_body);
}

#[tokio::test]
async fn only_a_recipient_can_mark_a_message_read() {
    let router = router();
    let message = send(&router, SALES, &[LOGISTICS], "Mine to read").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);

    let (status, error) = call(
        &router,
        Method::PATCH,
        &uri,
        Some(SALES),
        Some(json!({ "read": true })),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "NOT_A_RECIPIENT");
}

#[tokio::test]
async fn rejects_callers_who_are_not_known_employees() {
    let router = router();

    let (missing, error) = call(&router, Method::GET, "/api/v1/messages", None, None).await;
    let (unknown, _) = call(
        &router,
        Method::GET,
        "/api/v1/messages",
        Some("someone@example.com"),
        None,
    )
    .await;

    assert_eq!(missing, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
    assert_eq!(error["code"], "UNAUTHENTICATED");
}

#[tokio::test]
async fn rejects_invalid_messages_with_the_common_error_format() {
    let router = router();
    let post = |body: Value| {
        call(
            &router,
            Method::POST,
            "/api/v1/messages",
            Some(SALES),
            Some(body),
        )
    };

    let (status, error) =
        post(json!({ "to": ["nobody@amason.com"], "subject": "Hi", "body": "Hi" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "UNKNOWN_RECIPIENT");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("nobody@amason.com")
    );

    let (status, error) = post(json!({ "to": [], "subject": "Hi", "body": "Hi" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "INVALID_MESSAGE");

    let (status, error) = post(json!({ "to": [LOGISTICS], "subject": "Hi" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["code"], "INVALID_REQUEST");

    let (status, error) = call(
        &router,
        Method::GET,
        "/api/v1/messages/abc",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["code"], "INVALID_REQUEST");

    let (status, _) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=spam",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
