//! Internal mail API (COM-01), driven through the router as a client would.
//!
//! Every employee's mail is in their own mailbox on the mail server; here the
//! server is `MemoryMailboxes`, which delivers between its mailboxes as
//! Stalwart does. The database only holds the accounts and the audit log.

use api::jwt::Purpose;
use api::mail::{
    Addresses, MailFile, MailboxError, MailboxFuture, Mailboxes, MemoryMailboxes, NewMail,
    StoredMail, Synced, Verdict, sync_accounts,
};
use api::notifications::NotificationKind;
use api::{AppState, app};
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use domain::mail::Folder;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tower::ServiceExt;

const SALES: &str = "sales@amason.com";
const LOGISTICS: &str = "logistics@amason.com";
const ACCOUNTING: &str = "accounting@amason.com";
const PURCHASING: &str = "purchasing@amason.com";
const SUPPORT: &str = "support@amason.com";
/// The mail server's domain for these tests.
const DOMAIN: &str = "amas0n.test";

fn addresses() -> Addresses {
    Addresses {
        internal_domain: "amason.com".to_owned(),
        public_domain: DOMAIN.to_owned(),
    }
}

/// The address of an employee's mailbox on the server.
fn mailbox(corporate: &str) -> String {
    addresses().mailbox(corporate).unwrap()
}

struct MailFixture {
    router: Router,
    tokens: HashMap<&'static str, String>,
    boxes: Arc<MemoryMailboxes>,
}

impl MailFixture {
    /// A new router over an empty mail server: every check starts from no mail.
    fn fresh(&self, state: &AppState) -> Self {
        let boxes = Arc::new(MemoryMailboxes::default());
        Self {
            router: app(AppState::new(state.jwt.clone(), state.database.clone())
                .with_mailboxes(boxes.clone(), addresses())),
            tokens: self.tokens.clone(),
            boxes,
        }
    }
}

pub(super) async fn check(state: &AppState, password_hash: &str) {
    for (id, email) in [(10, SALES), (11, LOGISTICS), (12, ACCOUNTING)] {
        sqlx::query(
            "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at)
                     VALUES (?, ?, ?, 'employee', 1, UTC_TIMESTAMP())",
        )
        .bind(id)
        .bind(email)
        .bind(password_hash)
        .execute(&state.database)
        .await
        .unwrap();
    }

    let router = app(state.clone());
    let mut tokens = HashMap::new();
    for email in [SALES, LOGISTICS, ACCOUNTING] {
        let response = router
            .clone()
            .oneshot(
                Request::post("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"email": email, "password": "correct password"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&body).unwrap();
        tokens.insert(email, body["access_token"].as_str().unwrap().to_owned());
    }
    // #551: staff also log in with the user name of their address.
    let response = router
        .clone()
        .oneshot(
            Request::post("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"email": "Sales", "password": "correct password"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "the user name of sales@amason.com"
    );
    let fixture = MailFixture {
        router,
        tokens,
        boxes: Arc::default(),
    };
    sends_a_message_to_several_colleagues(fixture.fresh(state)).await;
    colleagues_are_told_once_it_is_in_their_inbox(state, &fixture).await;
    inbox_and_sent_folders_hold_the_right_messages(fixture.fresh(state)).await;
    folders_list_the_newest_message_first(fixture.fresh(state)).await;
    a_recipient_marks_a_message_as_read_and_unread(fixture.fresh(state)).await;
    opening_a_message_does_not_mark_it_read(fixture.fresh(state)).await;
    an_employee_never_sees_other_peoples_messages(fixture.fresh(state)).await;
    a_message_is_deleted_only_from_its_owners_mailbox(state, fixture.fresh(state)).await;
    only_a_recipient_can_mark_a_message_read(fixture.fresh(state)).await;
    rejects_callers_who_are_not_known_employees(fixture.fresh(state)).await;
    rejects_invalid_messages_with_the_common_error_format(fixture.fresh(state)).await;
    checks_the_token_purpose(state, fixture.fresh(state)).await;
    mail_needs_the_mail_server(state, &fixture).await;
    external_mail_goes_only_to_active_collaborators(state, &fixture).await;
    mail_from_outside_says_who_vouches_for_it(state, &fixture).await;
    attachments_reach_only_the_people_of_their_message(state, &fixture).await;
    the_allowlist_opens_outside_mail(state, &fixture).await;
    mailboxes_take_the_login_password(state, password_hash).await;
}

/// #551: an employee opens their mailbox from a mail client with the address
/// and password of the web, and loses it when they may no longer log in.
async fn mailboxes_take_the_login_password(state: &AppState, password_hash: &str) {
    let execute = |query: &'static str| async move {
        sqlx::query(query).execute(&state.database).await.unwrap();
    };
    execute(
        "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at) VALUES
         (70, 'former@amason.com', '$argon2id$v=19$m=19456,t=2,p=1$b2xk$b2xk', 'employee', 0, UTC_TIMESTAMP()),
         (71, 'legacy@amason.com', '$2b$12$notargon', 'employee', 1, UTC_TIMESTAMP()),
         (72, 'boss@amason.com', '$argon2id$v=19$m=19456,t=2,p=1$Ym9zcw$Ym9zcw', 'admin', 1, UTC_TIMESTAMP())",
    )
    .await;
    let boxes = MemoryMailboxes::default();
    let mut synced = Synced::new();

    sync_accounts(&state.database, &boxes, &addresses(), &mut synced)
        .await
        .unwrap();
    assert_eq!(
        boxes.password_of(&mailbox(SALES)).as_deref(),
        Some(password_hash)
    );
    assert_eq!(
        boxes.password_of(&mailbox("boss@amason.com")).as_deref(),
        Some("$argon2id$v=19$m=19456,t=2,p=1$Ym9zcw$Ym9zcw"),
        "administrators have a mailbox too"
    );
    for (who, why) in [
        ("former@amason.com", "a deactivated employee"),
        ("legacy@amason.com", "a hash the web does not accept"),
    ] {
        assert!(!boxes.created().contains(&mailbox(who)), "{why}");
    }
    assert!(
        boxes
            .created()
            .iter()
            .all(|created| created.ends_with(DOMAIN)),
        "collaborators get no mailbox"
    );

    // A new password, a deactivation and a new address reach the server on
    // the next pass.
    execute("UPDATE dev_app_user SET password_hash = '$argon2id$v=19$m=19456,t=2,p=1$bmV3$bmV3' WHERE id = 10").await;
    execute("UPDATE dev_app_user SET active = 0 WHERE id = 11").await;
    execute("UPDATE dev_app_user SET email = 'accounts@amason.com' WHERE id = 12").await;
    sync_accounts(&state.database, &boxes, &addresses(), &mut synced)
        .await
        .unwrap();
    assert_eq!(
        boxes.password_of(&mailbox(SALES)).as_deref(),
        Some("$argon2id$v=19$m=19456,t=2,p=1$bmV3$bmV3")
    );
    assert_eq!(boxes.password_of(&mailbox(LOGISTICS)), None);
    assert!(
        boxes.created().contains(&mailbox(LOGISTICS)),
        "the mail stays"
    );
    assert_eq!(boxes.password_of(&mailbox(ACCOUNTING)), None);
    assert_eq!(
        boxes
            .password_of(&mailbox("accounts@amason.com"))
            .as_deref(),
        Some(password_hash)
    );

    // Nothing changed: the server is not asked again.
    let before = synced.clone();
    sync_accounts(&state.database, &boxes, &addresses(), &mut synced)
        .await
        .unwrap();
    assert_eq!(synced, before);

    execute("UPDATE dev_app_user SET active = 1 WHERE id = 11").await;
    execute("UPDATE dev_app_user SET email = 'accounting@amason.com' WHERE id = 12").await;
    execute("DELETE FROM dev_app_user WHERE id IN (70, 71, 72)").await;
}

/// The id of the newest message in a user's inbox.
async fn newest_in_inbox(router: &MailFixture, user: &str) -> Value {
    let (status, inbox) = call(router, Method::GET, "/api/v1/messages", Some(user), None).await;
    assert_eq!(status, StatusCode::OK, "{inbox}");
    inbox[0]["id"].clone()
}

const BOUNDARY: &str = "mail-test-boundary";

/// A `multipart/form-data` body with the message and the given files.
fn form(message: &Value, files: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\n{message}\r\n"
    )
    .into_bytes();
    for (name, mime, bytes) in files {
        body.extend(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n"
            )
            .into_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend(format!("--{BOUNDARY}--\r\n").into_bytes());
    body
}

async fn post_form(router: &MailFixture, user: &str, body: Vec<u8>) -> (StatusCode, Value) {
    let response = router
        .router
        .clone()
        .oneshot(
            Request::post("/api/v1/messages")
                .header("authorization", format!("Bearer {}", router.tokens[user]))
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn download(router: &MailFixture, uri: &str, user: &str) -> (StatusCode, Vec<u8>) {
    let response = router
        .router
        .clone()
        .oneshot(
            Request::get(uri)
                .header("authorization", format!("Bearer {}", router.tokens[user]))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    if status == StatusCode::OK {
        assert_eq!(response.headers()["content-disposition"], "attachment");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    }
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, bytes.to_vec())
}

async fn call(
    router: &MailFixture,
    method: Method,
    uri: &str,
    user: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(user) = user {
        let token = router
            .tokens
            .get(user)
            .map_or("invalid-token", String::as_str);
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();

    let response = router.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, json)
}

async fn send(router: &MailFixture, from: &str, to: &[&str], subject: &str) -> Value {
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

async fn sends_a_message_to_several_colleagues(router: MailFixture) {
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

async fn inbox_and_sent_folders_hold_the_right_messages(router: MailFixture) {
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
    // Each mailbox keeps its own copy, with its own id.
    assert_eq!(inbox[0]["subject"], reply["subject"]);
    assert_eq!(inbox[0]["from"], LOGISTICS);
    assert_ne!(inbox[0]["id"], reply["id"]);
    assert_eq!(sent.as_array().unwrap().len(), 1);
    assert_eq!(sent[0]["id"], first["id"]);
}

async fn folders_list_the_newest_message_first(router: MailFixture) {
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

async fn an_employee_never_sees_other_peoples_messages(router: MailFixture) {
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

/// #558: each person deletes their own copy, from the inbox or Sent, and the
/// deletion is in the audit log without the body.
async fn a_message_is_deleted_only_from_its_owners_mailbox(state: &AppState, router: MailFixture) {
    let sent = send(&router, SALES, &[LOGISTICS], "To be deleted").await;
    let received = newest_in_inbox(&router, LOGISTICS).await;
    let uri = |id: &Value| format!("/api/v1/messages/{id}");

    let (status, _) = call(
        &router,
        Method::DELETE,
        &uri(&received),
        Some(ACCOUNTING),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &router,
        Method::DELETE,
        &uri(&received),
        Some(LOGISTICS),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, inbox) = call(
        &router,
        Method::GET,
        "/api/v1/messages",
        Some(LOGISTICS),
        None,
    )
    .await;
    assert_eq!(inbox, json!([]));
    let (status, _) = call(
        &router,
        Method::DELETE,
        &uri(&received),
        Some(LOGISTICS),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The sender's copy is theirs: it stays until they delete it.
    let (_, outbox) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(outbox[0]["id"], sent["id"]);
    let (status, _) = call(
        &router,
        Method::DELETE,
        &uri(&sent["id"]),
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let entries: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT user_id, data_before, data_after FROM dev_audit_log
         WHERE action = 'delete' AND entity = 'message' ORDER BY id",
    )
    .fetch_all(&state.database)
    .await
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0].0, entries[1].0), (11, 10));
    let before: Value = serde_json::from_str(entries[0].1.as_deref().unwrap()).unwrap();
    assert_eq!(before["subject"], "To be deleted");
    assert_eq!(before["from"], SALES);
    assert!(before.get("body").is_none());
    assert!(entries.iter().all(|(_, _, after)| after.is_none()));
}

async fn only_a_recipient_can_mark_a_message_read(router: MailFixture) {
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

async fn rejects_callers_who_are_not_known_employees(router: MailFixture) {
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

async fn rejects_invalid_messages_with_the_common_error_format(router: MailFixture) {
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

async fn a_recipient_marks_a_message_as_read_and_unread(router: MailFixture) {
    send(&router, SALES, &[LOGISTICS, ACCOUNTING], "Read me").await;
    let uri = format!(
        "/api/v1/messages/{}",
        newest_in_inbox(&router, LOGISTICS).await
    );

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
    let (_, opened) = call(&router, Method::GET, &uri, Some(LOGISTICS), None).await;
    assert_eq!(opened["read"], true);

    // Read state belongs to each recipient's own mailbox.
    let other = format!(
        "/api/v1/messages/{}",
        newest_in_inbox(&router, ACCOUNTING).await
    );
    let (_, other) = call(&router, Method::GET, &other, Some(ACCOUNTING), None).await;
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

async fn opening_a_message_does_not_mark_it_read(router: MailFixture) {
    send(&router, SALES, &[LOGISTICS], "Open me").await;
    let uri = format!(
        "/api/v1/messages/{}",
        newest_in_inbox(&router, LOGISTICS).await
    );

    let (status, opened) = call(&router, Method::GET, &uri, Some(LOGISTICS), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(opened["body"], "Hello");
    assert_eq!(opened["read"], false);
}

async fn checks_the_token_purpose(state: &AppState, mut fixture: MailFixture) {
    send(&fixture, SALES, &[LOGISTICS], "Token").await;
    let uri = format!(
        "/api/v1/messages/{}",
        newest_in_inbox(&fixture, LOGISTICS).await
    );

    for purpose in [Purpose::Refresh, Purpose::Simulator] {
        fixture
            .tokens
            .insert(LOGISTICS, state.jwt.issue(11, purpose).unwrap());
        let (status, error) = call(&fixture, Method::GET, &uri, Some(LOGISTICS), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(error["code"], "UNAUTHENTICATED");
    }
    let response = fixture
        .router
        .clone()
        .oneshot(
            Request::get(&uri)
                .header("x-user-email", LOGISTICS)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// Without a mail server there is nowhere to keep mail: nothing goes to the
/// database instead.
async fn mail_needs_the_mail_server(state: &AppState, base: &MailFixture) {
    let router = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())),
        tokens: base.tokens.clone(),
        boxes: Arc::default(),
    };
    for (method, uri, body) in [
        (Method::GET, "/api/v1/messages", None),
        (Method::GET, "/api/v1/messages/1", None),
        (
            Method::POST,
            "/api/v1/messages",
            Some(json!({ "to": [LOGISTICS], "subject": "Hi", "body": "Hi" })),
        ),
    ] {
        let (status, error) = call(&router, method, uri, Some(SALES), body).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        assert_eq!(error["code"], "MAIL_UNAVAILABLE");
    }
}

/// A mail server that, like Stalwart, accepts a submission before the copies
/// are in the inboxes: the first inbox lists come back empty.
struct SlowDelivery {
    inner: Arc<MemoryMailboxes>,
    empty_inbox_lists: AtomicU32,
}

impl Mailboxes for SlowDelivery {
    fn ensure(&self, mailbox: &str) -> MailboxFuture<'_, ()> {
        self.inner.ensure(mailbox)
    }
    fn set_password(&self, mailbox: &str, hash: Option<String>) -> MailboxFuture<'_, ()> {
        self.inner.set_password(mailbox, hash)
    }
    fn send(&self, mailbox: &str, mail: NewMail) -> MailboxFuture<'_, u64> {
        self.inner.send(mailbox, mail)
    }
    fn list(&self, mailbox: &str, folder: Folder) -> MailboxFuture<'_, Vec<StoredMail>> {
        let pending = folder == Folder::Inbox
            && self
                .empty_inbox_lists
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                    left.checked_sub(1)
                })
                .is_ok();
        if pending {
            return Box::pin(async { Ok(Vec::new()) });
        }
        self.inner.list(mailbox, folder)
    }
    fn get(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, Option<StoredMail>> {
        self.inner.get(mailbox, id)
    }
    fn set_seen(&self, mailbox: &str, id: u64, seen: bool) -> MailboxFuture<'_, bool> {
        self.inner.set_seen(mailbox, id, seen)
    }
    fn delete(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, bool> {
        self.inner.delete(mailbox, id)
    }
}

/// `/ws/notifications` (ADR 0009): each colleague's open web learns of a
/// message sent from the web once the server has put it in their inbox, with
/// the id of their own copy; the sender is not told.
async fn colleagues_are_told_once_it_is_in_their_inbox(state: &AppState, base: &MailFixture) {
    let boxes = Arc::new(MemoryMailboxes::default());
    let slow = Arc::new(SlowDelivery {
        inner: boxes.clone(),
        empty_inbox_lists: AtomicU32::new(3),
    });
    let shared = AppState::new(state.jwt.clone(), state.database.clone())
        .with_mailboxes(slow.clone(), addresses());
    let notifications = shared.events.notifications().clone();
    let (mut sales, mut logistics, mut accounting) = (
        notifications.subscribe(10),
        notifications.subscribe(11),
        notifications.subscribe(12),
    );
    let router = MailFixture {
        router: app(shared),
        tokens: base.tokens.clone(),
        boxes,
    };

    send(&router, SALES, &[LOGISTICS, ACCOUNTING, LOGISTICS], "Live").await;
    // Every early check found nothing, so nothing was pushed for those.
    for (recipient, live) in [(LOGISTICS, &mut logistics), (ACCOUNTING, &mut accounting)] {
        let received = tokio::time::timeout(Duration::from_secs(5), live.next())
            .await
            .expect("the recipient is told")
            .unwrap();
        assert_eq!(received.kind, NotificationKind::MailReceived);
        assert_eq!(
            json!(received.id),
            newest_in_inbox(&router, recipient).await
        );
    }
    assert_eq!(slow.empty_inbox_lists.load(Ordering::SeqCst), 0);
    // Once each, although LOGISTICS was named twice, and never the sender.
    for live in [&mut logistics, &mut accounting, &mut sales] {
        assert!(
            tokio::time::timeout(Duration::from_millis(1200), live.next())
                .await
                .is_err()
        );
    }
}

/// A mail server that accepts logins but cannot send.
struct FailingMailboxes;

impl Mailboxes for FailingMailboxes {
    fn ensure(&self, _: &str) -> MailboxFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }
    fn set_password(&self, _: &str, _: Option<String>) -> MailboxFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }
    fn send(&self, _: &str, _: NewMail) -> MailboxFuture<'_, u64> {
        Box::pin(async { Err(MailboxError("simulated failure".to_owned())) })
    }
    fn list(&self, _: &str, _: Folder) -> MailboxFuture<'_, Vec<StoredMail>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get(&self, _: &str, _: u64) -> MailboxFuture<'_, Option<StoredMail>> {
        Box::pin(async { Ok(None) })
    }
    fn set_seen(&self, _: &str, _: u64, _: bool) -> MailboxFuture<'_, bool> {
        Box::pin(async { Ok(false) })
    }
    fn delete(&self, _: &str, _: u64) -> MailboxFuture<'_, bool> {
        Box::pin(async { Ok(false) })
    }
}

const PARTNER: &str = "partner@example.com";
const FORMER_PARTNER: &str = "former@example.com";

/// COM-02 and COM-03: collaborators get the message from the server,
/// anyone else outside off the allowlist is a 422.
async fn external_mail_goes_only_to_active_collaborators(state: &AppState, base: &MailFixture) {
    for (id, email, active) in [(13, PARTNER, 1), (14, FORMER_PARTNER, 0)] {
        sqlx::query(
            "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at)
                     VALUES (?, ?, 'unused', 'collaborator', ?, UTC_TIMESTAMP())",
        )
        .bind(id)
        .bind(email)
        .bind(active)
        .execute(&state.database)
        .await
        .unwrap();
    }
    let router = base.fresh(state);
    let post = |to: Value| {
        call(
            &router,
            Method::POST,
            "/api/v1/messages",
            Some(SALES),
            Some(json!({ "to": to, "subject": "Offer", "body": "Hello" })),
        )
    };

    let (status, sent) = post(json!([PARTNER, LOGISTICS])).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(sent["to"], json!([PARTNER, LOGISTICS]));
    // The colleague's copy stays on the server: only the collaborator's leaves.
    let outside = router.boxes.outside();
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].0, PARTNER);
    assert_eq!(
        outside[0].1.to,
        [PARTNER.to_owned(), mailbox(LOGISTICS)],
        "the collaborator sees the colleague's address on the server"
    );
    assert_eq!(newest_in_inbox(&router, LOGISTICS).await, json!(1));

    for rejected in [FORMER_PARTNER, "stranger@example.com"] {
        let (status, error) = post(json!([rejected])).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{rejected}");
        assert_eq!(error["code"], "RECIPIENT_NOT_ALLOWED");
    }
    assert_eq!(router.boxes.outside().len(), 1);

    // A message the server could not send is not in Sent.
    let failing = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())
            .with_mailboxes(Arc::new(FailingMailboxes), addresses())),
        tokens: base.tokens.clone(),
        boxes: Arc::default(),
    };
    let (status, error) = call(
        &failing,
        Method::POST,
        "/api/v1/messages",
        Some(SALES),
        Some(json!({ "to": [PARTNER], "subject": "Offer", "body": "Hello" })),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error["code"], "MAIL_SEND_FAILED");
}

/// COM-04 and COM-06: the web learns whether the server could vouch for the
/// sender of what reached the mailbox (the allowlist is the server's check).
async fn mail_from_outside_says_who_vouches_for_it(state: &AppState, base: &MailFixture) {
    // Runs after the COM-03 check, which registered PARTNER and FORMER_PARTNER.
    for (id, email) in [(15, PURCHASING), (16, SUPPORT)] {
        sqlx::query(
            "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at)
                     VALUES (?, ?, '', 'employee', 1, UTC_TIMESTAMP())",
        )
        .bind(id)
        .bind(email)
        .execute(&state.database)
        .await
        .unwrap();
    }
    let mut router = base.fresh(state);
    router
        .tokens
        .insert(PURCHASING, state.jwt.issue(15, Purpose::Access).unwrap());
    router.boxes.ensure(&mailbox(SALES)).await.unwrap();
    let incoming = |from: &str, verdict| StoredMail {
        id: 0,
        from: from.to_owned(),
        to: vec![mailbox(SALES)],
        subject: "Re: Offer".to_owned(),
        body: "Deal".to_owned(),
        sent_at: 1_800_000_000,
        seen: None,
        verdict,
        attachments: Vec::new(),
    };
    let cases = [
        (PARTNER, Verdict::Authenticated, Some("verified")),
        (
            "stranger@example.com",
            Verdict::NotAuthenticated,
            Some("unverified"),
        ),
        // Our own domains and any account, even a former one, may be imitated.
        (
            &mailbox(PURCHASING) as &str,
            Verdict::NotAuthenticated,
            Some("unverified_identity"),
        ),
        (
            "unknown@amason.com",
            Verdict::NotAuthenticated,
            Some("unverified_identity"),
        ),
        (
            FORMER_PARTNER,
            Verdict::NotAuthenticated,
            Some("unverified_identity"),
        ),
        // Sent from an account of the server: internal mail.
        (&mailbox(SUPPORT) as &str, Verdict::Local, None),
    ];
    for (from, verdict, _) in &cases {
        router
            .boxes
            .receive(&mailbox(SALES), incoming(from, *verdict));
    }

    let (_, inbox) = call(&router, Method::GET, "/api/v1/messages", Some(SALES), None).await;
    let inbox = inbox.as_array().unwrap();
    assert_eq!(inbox.len(), cases.len(), "{inbox:?}");
    for (from, _, origin) in cases {
        // Employees appear with their address in the database.
        let shown = addresses().corporate(from);
        let row = inbox
            .iter()
            .find(|row| row["from"] == shown.as_str())
            .unwrap();
        let origin = origin.map_or(Value::Null, Value::from);
        assert_eq!(
            row.get("inbound_origin").cloned().unwrap_or(Value::Null),
            origin,
            "{from}"
        );
        let path = format!("/api/v1/messages/{}", row["id"]);
        let (status, detail) = call(&router, Method::GET, &path, Some(SALES), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            detail.get("inbound_origin").cloned().unwrap_or(Value::Null),
            origin
        );
        // Only the mailbox it reached can open it, not the person it names.
        let (status, _) = call(&router, Method::GET, &path, Some(PURCHASING), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{from}");
    }
    assert!(inbox.iter().all(|m| m["read"] == false));

    // Receiving from anyone does not open sending: a reply to them is refused.
    let (status, error) = call(
        &router,
        Method::POST,
        "/api/v1/messages",
        Some(SALES),
        Some(json!({ "to": ["stranger@example.com"], "subject": "Re: Re: Offer", "body": "Hi" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "RECIPIENT_NOT_ALLOWED");
    assert!(router.boxes.outside().is_empty());
}

/// COM-09: files travel inside the message, and each mailbox gives them only
/// to its owner.
async fn attachments_reach_only_the_people_of_their_message(state: &AppState, base: &MailFixture) {
    // Runs after the COM-04 check, which registered PURCHASING and SUPPORT.
    let mut router = base.fresh(state);
    for (id, email) in [(15, PURCHASING), (16, SUPPORT)] {
        router
            .tokens
            .insert(email, state.jwt.issue(id, Purpose::Access).unwrap());
    }
    let message = json!({ "to": [PURCHASING, PARTNER], "subject": "Offer", "body": "Attached" });

    let (status, sent) = post_form(
        &router,
        SALES,
        form(
            &message,
            &[
                ("offer.pdf", "application/pdf", b"%PDF-1.4 offer"),
                (
                    "C:\\photos\\van.jpg",
                    "application/octet-stream",
                    b"jpeg bytes",
                ),
            ],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
    let files = sent["attachments"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["id"], 1);
    assert_eq!(files[0]["name"], "offer.pdf");
    assert_eq!(files[0]["mime_type"], "application/pdf");
    assert_eq!(files[0]["size_bytes"], 14);
    // The folder the browser sent is dropped and the type comes from the name.
    assert_eq!(files[1]["name"], "van.jpg");
    assert_eq!(files[1]["mime_type"], "image/jpeg");
    // The collaborator gets the files inside the message.
    let outgoing = router.boxes.outside();
    assert_eq!(outgoing.len(), 1);
    assert_eq!(
        outgoing[0].1.attachments[0],
        MailFile {
            name: "offer.pdf".to_owned(),
            mime_type: "application/pdf".to_owned(),
            bytes: b"%PDF-1.4 offer".to_vec(),
        }
    );

    let sent_uri = format!("/api/v1/messages/{}", sent["id"]);
    let received_id = newest_in_inbox(&router, PURCHASING).await;
    let received_uri = format!("/api/v1/messages/{received_id}");
    let (_, opened) = call(&router, Method::GET, &received_uri, Some(PURCHASING), None).await;
    assert_eq!(opened["attachments"], sent["attachments"]);
    // Plain JSON messages keep working and have no attachments.
    let plain = send(&router, SALES, &[PURCHASING], "No files").await;
    assert_eq!(plain["attachments"], json!([]));

    for (uri, user) in [(&sent_uri, SALES), (&received_uri, PURCHASING)] {
        let (status, bytes) = download(&router, &format!("{uri}/attachments/1"), user).await;
        assert_eq!(status, StatusCode::OK, "{user}");
        assert_eq!(bytes, b"%PDF-1.4 offer");
    }
    // Someone outside the message, or a file the message does not have, gets 404.
    let plain_uri = format!("/api/v1/messages/{}/attachments/1", plain["id"]);
    for (uri, user) in [
        (format!("{sent_uri}/attachments/1"), SUPPORT),
        (plain_uri, SALES),
        (format!("{sent_uri}/attachments/999"), SALES),
        (format!("{sent_uri}/attachments/0"), SALES),
    ] {
        assert_eq!(
            download(&router, &uri, user).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    let audited: Vec<(i32, String, String, i64)> = sqlx::query_as(
        "SELECT user_id, action, entity, entity_id FROM dev_audit_log
         WHERE entity = 'message_attachment' ORDER BY id",
    )
    .fetch_all(&state.database)
    .await
    .unwrap();
    let download_of = |user, id: &Value| {
        (
            user,
            "download".to_owned(),
            "message_attachment".to_owned(),
            id.as_i64().unwrap(),
        )
    };
    assert_eq!(
        audited,
        [download_of(10, &sent["id"]), download_of(15, &received_id)]
    );

    // The limits: type, size, number and total.
    let refused = |files: Vec<(&'static str, &'static str, Vec<u8>)>| {
        let router = &router;
        let message = json!({ "to": [PURCHASING], "subject": "Files", "body": "x" });
        async move {
            let files: Vec<(&str, &str, &[u8])> = files
                .iter()
                .map(|(name, mime, bytes)| (*name, *mime, bytes.as_slice()))
                .collect();
            post_form(router, SALES, form(&message, &files)).await
        }
    };
    let mib = 1024 * 1024;
    let cases = [
        (
            vec![("run.exe", "application/octet-stream", vec![1])],
            StatusCode::UNPROCESSABLE_ENTITY,
            "ATTACHMENT_TYPE_NOT_ALLOWED",
        ),
        (
            vec![("big.pdf", "application/pdf", vec![0; 10 * mib + 1])],
            StatusCode::PAYLOAD_TOO_LARGE,
            "ATTACHMENT_TOO_LARGE",
        ),
        (
            vec![("a.txt", "text/plain", vec![1]); 6],
            StatusCode::UNPROCESSABLE_ENTITY,
            "TOO_MANY_ATTACHMENTS",
        ),
        (
            vec![("a.pdf", "application/pdf", vec![0; 8 * mib]); 2],
            StatusCode::PAYLOAD_TOO_LARGE,
            "ATTACHMENTS_TOO_LARGE",
        ),
        (
            vec![("a.pdf", "application/pdf", vec![0; 9 * mib]); 3],
            StatusCode::PAYLOAD_TOO_LARGE,
            "ATTACHMENTS_TOO_LARGE",
        ),
    ];
    for (files, status, code) in cases {
        let (got, error) = refused(files).await;
        assert_eq!((got, error["code"].as_str().unwrap()), (status, code));
    }
    let (_, sent_folder) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(
        sent_folder.as_array().unwrap().len(),
        2,
        "refused mail is not sent"
    );
}

const ADMIN: &str = "director@amason.com";
const CUSTOMER: &str = "client@example.org";
const HOOK_SECRET: &str = "a-test-hook-secret-of-at-least-32-chars";

/// Asks the hook about one recipient, as the mail server does.
async fn hook(
    router: &MailFixture,
    secret: Option<&str>,
    login: Option<&str>,
    from: &str,
    to: &str,
) -> (StatusCode, Value) {
    use base64::Engine;
    let mut context = json!({"stage": "rcpt"});
    if let Some(login) = login {
        context["sasl"] = json!({ "login": login });
    }
    let body = json!({
        "context": context,
        "envelope": {"from": {"address": from}, "to": [{"address": to}]}
    });
    let mut request =
        Request::post("/api/v1/internal/mail-hook").header("content-type", "application/json");
    if let Some(secret) = secret {
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("stalwart:{secret}"));
        request = request.header("authorization", format!("Basic {basic}"));
    }
    let response = router
        .router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

/// #552: the administrator's allowlist decides which outside addresses mail
/// goes to and comes from, on the web and on the mail server.
async fn the_allowlist_opens_outside_mail(state: &AppState, base: &MailFixture) {
    for (id, email, kind) in [(18, ADMIN, "admin"), (19, CUSTOMER, "customer")] {
        sqlx::query(
            "INSERT INTO dev_app_user (id, email, password_hash, type, active, updated_at)
                     VALUES (?, ?, '', ?, 1, UTC_TIMESTAMP())",
        )
        .bind(id)
        .bind(email)
        .bind(kind)
        .execute(&state.database)
        .await
        .unwrap();
    }
    let mut router = base.fresh(state);
    router
        .tokens
        .insert(ADMIN, state.jwt.issue(18, Purpose::Access).unwrap());
    let list = "/api/v1/mail/allowlist";
    let add = |entry: &str| {
        call(
            &router,
            Method::POST,
            list,
            Some(ADMIN),
            Some(json!({ "entry": entry })),
        )
    };

    // Only the administrator manages it, and only with outside entries.
    let (status, _) = call(&router, Method::GET, list, Some(SALES), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (entry, code) in [
        ("not a domain", "INVALID_ALLOWLIST_ENTRY"),
        ("a@b@c.com", "INVALID_ALLOWLIST_ENTRY"),
        ("localhost", "INVALID_ALLOWLIST_ENTRY"),
        ("amason.com", "OWN_DOMAIN"),
        (&format!("x@{DOMAIN}") as &str, "OWN_DOMAIN"),
    ] {
        let (status, error) = add(entry).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{entry}");
        assert_eq!(error["code"], code, "{entry}");
    }
    let (status, saved) = add(" @Allowed.Example ").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(saved, json!({"entry": "allowed.example", "kind": "domain"}));
    let (status, error) = add("allowed.example").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "ALREADY_ALLOWED");
    let (status, _) = add("one@other.example").await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, entries) = call(&router, Method::GET, list, Some(ADMIN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        entries,
        json!([
            {"entry": "allowed.example", "kind": "domain"},
            {"entry": "one@other.example", "kind": "address"}
        ])
    );
    let logged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dev_audit_log WHERE user_id = 18 AND entity = 'mail_allowlist' AND action = 'create'",
    )
    .fetch_one(&state.database)
    .await
    .unwrap();
    assert_eq!(logged, 2);

    // The web: a listed domain, a listed address and a customer may be
    // written to; anyone else is refused and the refusal is audited.
    let send = |to: &str| {
        call(
            &router,
            Method::POST,
            "/api/v1/messages",
            Some(SALES),
            Some(json!({ "to": [to], "subject": "Offer", "body": "Hello" })),
        )
    };
    for allowed in ["Ana@allowed.example", "one@other.example", CUSTOMER] {
        let (status, sent) = send(allowed).await;
        assert_eq!(status, StatusCode::CREATED, "{allowed}: {sent}");
    }
    let (status, error) = send("two@other.example").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "RECIPIENT_NOT_ALLOWED");
    let denied: String = sqlx::query_scalar(
        "SELECT data_after FROM dev_audit_log WHERE user_id = 10 AND action = 'denied' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&state.database)
    .await
    .unwrap();
    let denied: Value = serde_json::from_str(&denied).unwrap();
    assert_eq!(denied["channel"], "web");
    assert_eq!(denied["to"], "two@other.example");
    assert_eq!(router.boxes.outside().len(), 3);

    // The mail server: without the secret the check does not exist, and it
    // only answers whoever knows it.
    let (status, _) = hook(
        &router,
        Some(HOOK_SECRET),
        None,
        "a@b.example",
        &mailbox(SALES),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let hooked = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())
            .with_mailboxes(router.boxes.clone(), addresses())
            .with_mail_hook_secret(HOOK_SECRET.to_owned())),
        tokens: router.tokens.clone(),
        boxes: router.boxes.clone(),
    };
    let (status, _) = hook(&hooked, None, None, "a@b.example", &mailbox(SALES)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = hook(&hooked, Some("wrong"), None, "a@b.example", &mailbox(SALES)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let sales = mailbox(SALES);
    let app_account = format!("amason-dev@{DOMAIN}");
    let cases: [(Option<&str>, &str, &str, &str, &str); 10] = [
        // From a mail client: an employee writing outside.
        (
            Some(&sales),
            &sales,
            "stranger@nowhere.example",
            "reject",
            "not listed",
        ),
        (
            Some(&sales),
            &sales,
            "b@allowed.example",
            "accept",
            "listed domain",
        ),
        (Some(&sales), &sales, CUSTOMER, "accept", "customer account"),
        (
            Some(&sales),
            &sales,
            &mailbox(LOGISTICS),
            "accept",
            "a colleague",
        ),
        // The application's own account sends system mail to anyone.
        (
            Some(&app_account),
            &app_account,
            "stranger@nowhere.example",
            "accept",
            "system mail",
        ),
        // From the Internet to an employee.
        (
            None,
            "stranger@nowhere.example",
            &sales,
            "reject",
            "unknown sender",
        ),
        (
            None,
            "one@other.example",
            &sales,
            "accept",
            "listed address",
        ),
        (None, "", &sales, "accept", "a bounce"),
        (
            None,
            &mailbox(LOGISTICS),
            &sales,
            "reject",
            "our domain without logging in",
        ),
        (
            None,
            "stranger@nowhere.example",
            &format!("postmaster@{DOMAIN}"),
            "accept",
            "no employee",
        ),
    ];
    for (login, from, to, action, why) in cases {
        let (status, answer) = hook(&hooked, Some(HOOK_SECRET), login, from, to).await;
        assert_eq!(status, StatusCode::OK, "{why}");
        assert_eq!(answer["action"], action, "{why}: {answer}");
        if action == "reject" {
            assert_eq!(answer["response"]["status"], 550, "{why}");
        }
    }
    let refused: Vec<String> = sqlx::query_scalar(
        "SELECT data_after FROM dev_audit_log WHERE action = 'denied' AND user_id = 10 ORDER BY id DESC LIMIT 3",
    )
    .fetch_all(&state.database)
    .await
    .unwrap();
    let channels: Vec<Value> = refused
        .iter()
        .map(|row| serde_json::from_str::<Value>(row).unwrap()["channel"].clone())
        .collect();
    assert_eq!(
        channels,
        [json!("incoming"), json!("incoming"), json!("client")]
    );

    // Removing an entry closes it again, on the web and on the server.
    let (status, _) = call(
        &router,
        Method::DELETE,
        &format!("{list}/allowed.example"),
        Some(ADMIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &router,
        Method::DELETE,
        &format!("{list}/allowed.example"),
        Some(ADMIN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send("ana@allowed.example").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, answer) = hook(
        &hooked,
        Some(HOOK_SECRET),
        None,
        "b@allowed.example",
        &sales,
    )
    .await;
    assert_eq!(answer["action"], "reject");

    for query in [
        "DELETE FROM dev_setting WHERE setting_key LIKE 'mail.allow:%'",
        "DELETE FROM dev_audit_log WHERE action = 'denied' OR entity = 'mail_allowlist'",
        "DELETE FROM dev_app_user WHERE id IN (18, 19)",
    ] {
        sqlx::query(query).execute(&state.database).await.unwrap();
    }
}
