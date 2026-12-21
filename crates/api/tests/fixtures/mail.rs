//! Internal mail API (COM-01), driven through the router as a client would.

use api::jwt::Purpose;
use api::mail::{Delivery, InboundMail, IncomingMail, MailFile, MailSink, RecordingTransport};
use api::notifications::{Notification, NotificationKind};
use api::{AppState, app};
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tower::ServiceExt;

const SALES: &str = "sales@amason.com";
const LOGISTICS: &str = "logistics@amason.com";
const ACCOUNTING: &str = "accounting@amason.com";
const PURCHASING: &str = "purchasing@amason.com";
const SUPPORT: &str = "support@amason.com";

struct MailFixture {
    router: Router,
    tokens: HashMap<&'static str, String>,
}

impl MailFixture {
    /// A new router over an empty mailbox: every check starts from no mail.
    async fn fresh(&self, state: &AppState) -> Self {
        clear(state).await;
        Self {
            router: app(AppState::new(state.jwt.clone(), state.database.clone())),
            tokens: self.tokens.clone(),
        }
    }
}

/// Mail is stored in MariaDB (COM-08), so it outlives each router.
async fn clear(state: &AppState) {
    sqlx::query("DELETE FROM dev_message")
        .execute(&state.database)
        .await
        .unwrap();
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
    let fixture = MailFixture { router, tokens };
    sends_a_message_to_several_colleagues(fixture.fresh(state).await).await;
    recipients_are_told_as_soon_as_it_arrives(state, &fixture).await;
    // The first send and list ran without the rollout column. Apply the
    // real migration twice and continue testing with the same AppState.
    for _ in 0..2 {
        sqlx::raw_sql(include_str!(
            "../../../../docs/database/0015_add_inbound_mail_origin.sql"
        ))
        .execute(&state.database)
        .await
        .expect("the mail origin migration must be repeatable");
    }
    inbox_and_sent_folders_hold_the_right_messages(fixture.fresh(state).await).await;
    folders_list_the_newest_message_first(fixture.fresh(state).await).await;
    a_recipient_marks_a_message_as_read_and_unread(fixture.fresh(state).await).await;
    opening_a_message_does_not_mark_it_read(fixture.fresh(state).await).await;
    an_employee_never_sees_other_peoples_messages(fixture.fresh(state).await).await;
    only_a_recipient_can_mark_a_message_read(fixture.fresh(state).await).await;
    rejects_callers_who_are_not_known_employees(fixture.fresh(state).await).await;
    rejects_invalid_messages_with_the_common_error_format(fixture.fresh(state).await).await;
    mail_survives_a_restart_of_the_api(state, fixture.fresh(state).await).await;
    checks_token_purpose_and_keeps_mail_with_its_account(state, fixture.fresh(state).await).await;
    external_mail_goes_only_to_active_collaborators(state, &fixture).await;
    incoming_mail_reaches_the_mailbox_in_its_plus_part(state, &fixture).await;
    attachments_reach_only_the_people_of_their_message(state, &fixture).await;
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

/// COM-09: files go out with the message, are kept in the document storage
/// and only the sender and the recipients can download them.
async fn attachments_reach_only_the_people_of_their_message(state: &AppState, base: &MailFixture) {
    clear(state).await;
    let root = std::env::temp_dir().join(format!("amason-mail-{}", std::process::id()));
    let transport = Arc::new(RecordingTransport::default());
    let shared = AppState::new(state.jwt.clone(), state.database.clone())
        .with_document_root(root.clone())
        .with_mail_transport(transport.clone());
    // Earlier checks renamed LOGISTICS and ACCOUNTING, so use the two
    // employees of the IMAP check: PURCHASING receives, SUPPORT is outside.
    let mut tokens = base.tokens.clone();
    for (id, email) in [(15, PURCHASING), (16, SUPPORT)] {
        tokens.insert(email, state.jwt.issue(id, Purpose::Access).unwrap());
    }
    let router = MailFixture {
        router: app(shared.clone()),
        tokens,
    };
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
    assert_eq!(files[0]["name"], "offer.pdf");
    assert_eq!(files[0]["mime_type"], "application/pdf");
    assert_eq!(files[0]["size_bytes"], 14);
    // The folder the browser sent is dropped and the type comes from the name.
    assert_eq!(files[1]["name"], "van.jpg");
    assert_eq!(files[1]["mime_type"], "image/jpeg");
    // The collaborator gets the files by SMTP.
    let outgoing = transport.sent();
    assert_eq!(outgoing.len(), 1);
    assert_eq!(
        outgoing[0].attachments[0],
        MailFile {
            name: "offer.pdf".to_owned(),
            mime_type: "application/pdf".to_owned(),
            bytes: b"%PDF-1.4 offer".to_vec(),
        }
    );

    let message_uri = format!("/api/v1/messages/{}", sent["id"]);
    let (_, opened) = call(&router, Method::GET, &message_uri, Some(PURCHASING), None).await;
    assert_eq!(opened["attachments"], sent["attachments"]);
    // Plain JSON messages keep working and have no attachments.
    let plain = send(&router, SALES, &[PURCHASING], "No files").await;
    assert_eq!(plain["attachments"], json!([]));

    let file_uri = format!("{message_uri}/attachments/{}", files[0]["id"]);
    for user in [SALES, PURCHASING] {
        let (status, bytes) = download(&router, &file_uri, user).await;
        assert_eq!(status, StatusCode::OK, "{user}");
        assert_eq!(bytes, b"%PDF-1.4 offer");
    }
    // Someone outside the message, or the right file under another message,
    // gets the same 404 as a file that does not exist.
    let plain_uri = format!(
        "/api/v1/messages/{}/attachments/{}",
        plain["id"], files[0]["id"]
    );
    for (uri, user) in [
        (file_uri.as_str(), SUPPORT),
        (plain_uri.as_str(), PURCHASING),
        (&format!("{message_uri}/attachments/999") as &str, SALES),
    ] {
        assert_eq!(
            download(&router, uri, user).await.0,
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
    let id = files[0]["id"].as_i64().unwrap();
    assert_eq!(
        audited,
        [
            (
                10,
                "download".to_owned(),
                "message_attachment".to_owned(),
                id
            ),
            (
                15,
                "download".to_owned(),
                "message_attachment".to_owned(),
                id
            ),
        ]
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
        "refused mail is not stored"
    );

    // Incoming mail keeps the files that fit the same limits.
    let sink = IncomingMail {
        service: shared.mail.clone(),
        internal_domain: "amason.com".to_owned(),
        storage: shared.document_storage.clone(),
    };
    let file = |name: &str, mime: &str, bytes: &[u8]| MailFile {
        name: name.to_owned(),
        mime_type: mime.to_owned(),
        bytes: bytes.to_vec(),
    };
    let mail = InboundMail {
        id: 2,
        from: PARTNER.to_owned(),
        recipients: vec!["amason.project+sales@gmail.com".to_owned()],
        subject: "Invoice".to_owned(),
        body: "Attached".to_owned(),
        attachments: vec![
            file("invoice.pdf", "application/pdf", b"%PDF invoice"),
            file("macro.exe", "application/x-msdownload", b"MZ"),
        ],
        authenticated: true,
        checks: "mx.google.com: dmarc=pass".to_owned(),
    };
    assert_eq!(
        sink.deliver("sales", &mail).await.unwrap(),
        Delivery::Delivered
    );
    let (_, inbox) = call(&router, Method::GET, "/api/v1/messages", Some(SALES), None).await;
    let received = format!("/api/v1/messages/{}", inbox[0]["id"]);
    let (_, received_mail) = call(&router, Method::GET, &received, Some(SALES), None).await;
    let kept = received_mail["attachments"].as_array().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["name"], "invoice.pdf");
    let (status, bytes) = download(
        &router,
        &format!("{received}/attachments/{}", kept[0]["id"]),
        SALES,
    )
    .await;
    assert_eq!(
        (status, bytes.as_slice()),
        (StatusCode::OK, b"%PDF invoice".as_slice())
    );
    let _ = std::fs::remove_dir_all(root);
}

const PARTNER: &str = "partner@example.com";
const FORMER_PARTNER: &str = "former@example.com";

/// COM-03: collaborators receive the message over SMTP, anyone else is a 409.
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
    clear(state).await;
    let transport = Arc::new(RecordingTransport::default());
    let router = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())
            .with_mail_transport(transport.clone())),
        tokens: base.tokens.clone(),
    };
    let post = |to: Value| {
        call(
            &router,
            Method::POST,
            "/api/v1/messages",
            Some(SALES),
            Some(json!({ "to": to, "subject": "Offer", "body": "Hello" })),
        )
    };

    let (status, _) = post(json!([PARTNER, LOGISTICS])).await;
    assert_eq!(status, StatusCode::CREATED);
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    // Colleagues never leave the system: only the collaborator is an SMTP recipient.
    assert_eq!(sent[0].to, [PARTNER]);
    assert_eq!(sent[0].sender, SALES);

    let (_, sent_folder) = call(
        &router,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(sent_folder.as_array().unwrap().len(), 1);

    for rejected in [FORMER_PARTNER, "stranger@example.com"] {
        let (status, error) = post(json!([rejected])).await;
        assert_eq!(status, StatusCode::CONFLICT, "{rejected}");
        assert_eq!(error["code"], "RECIPIENT_NOT_COLLABORATOR");
    }
    assert_eq!(transport.sent().len(), 1);

    // Without SMTP settings the API refuses instead of pretending to send.
    let (status, error) = call(
        &base.fresh(state).await,
        Method::POST,
        "/api/v1/messages",
        Some(SALES),
        Some(json!({ "to": [PARTNER], "subject": "Offer", "body": "Hello" })),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error["code"], "EXTERNAL_MAIL_UNAVAILABLE");

    // A failed delivery leaves nothing in the sent folder.
    clear(state).await;
    let failing = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())
            .with_mail_transport(Arc::new(RecordingTransport::failing()))),
        tokens: base.tokens.clone(),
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
    assert_eq!(error["code"], "EXTERNAL_MAIL_FAILED");
    let (_, sent_folder) = call(
        &failing,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;
    assert!(sent_folder.as_array().unwrap().is_empty());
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

/// `/ws/notifications` (ADR 0009): each recipient's open web learns of the
/// message as soon as it is stored; the sender is not told.
async fn recipients_are_told_as_soon_as_it_arrives(state: &AppState, base: &MailFixture) {
    clear(state).await;
    let shared = AppState::new(state.jwt.clone(), state.database.clone());
    let notifications = shared.events.notifications().clone();
    let (mut sales, mut logistics, mut accounting) = (
        notifications.subscribe(10),
        notifications.subscribe(11),
        notifications.subscribe(12),
    );
    let router = MailFixture {
        router: app(shared),
        tokens: base.tokens.clone(),
    };

    let message = send(&router, SALES, &[LOGISTICS, ACCOUNTING], "Live").await;
    let expected = Notification {
        kind: NotificationKind::MailReceived,
        id: message["id"].as_u64().unwrap(),
    };
    for recipient in [&mut logistics, &mut accounting] {
        let received = tokio::time::timeout(Duration::from_secs(2), recipient.next())
            .await
            .expect("the recipient is told");
        assert_eq!(received, Ok(expected));
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(200), sales.next())
            .await
            .is_err(),
        "the sender is not told"
    );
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
    assert_eq!(inbox[0]["id"], reply["id"]);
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

async fn a_recipient_marks_a_message_as_read_and_unread(router: MailFixture) {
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

async fn opening_a_message_does_not_mark_it_read(router: MailFixture) {
    let message = send(&router, SALES, &[LOGISTICS], "Open me").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);

    let (status, opened) = call(&router, Method::GET, &uri, Some(LOGISTICS), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(opened["body"], "Hello");
    assert_eq!(opened["read"], false);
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

/// COM-08: messages and read state live in MariaDB, not in the process.
async fn mail_survives_a_restart_of_the_api(state: &AppState, router: MailFixture) {
    let message = send(&router, SALES, &[LOGISTICS, ACCOUNTING], "Kept").await;
    let uri = format!("/api/v1/messages/{}", message["id"]);
    call(
        &router,
        Method::PATCH,
        &uri,
        Some(LOGISTICS),
        Some(json!({ "read": true })),
    )
    .await;

    let restarted = MailFixture {
        router: app(AppState::new(state.jwt.clone(), state.database.clone())),
        tokens: router.tokens.clone(),
    };
    let (status, kept) = call(&restarted, Method::GET, &uri, Some(LOGISTICS), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kept["subject"], "Kept");
    assert_eq!(kept["from"], SALES);
    assert_eq!(kept["to"], json!([LOGISTICS, ACCOUNTING]));
    assert_eq!(kept["sent_at"], message["sent_at"]);
    assert_eq!(kept["read"], true);
    let (_, inbox) = call(
        &restarted,
        Method::GET,
        "/api/v1/messages",
        Some(ACCOUNTING),
        None,
    )
    .await;
    assert_eq!(inbox[0]["id"], message["id"]);
    assert_eq!(inbox[0]["read"], false);
    let (_, sent) = call(
        &restarted,
        Method::GET,
        "/api/v1/messages?folder=sent",
        Some(SALES),
        None,
    )
    .await;
    assert_eq!(sent.as_array().unwrap().len(), 1);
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

async fn checks_token_purpose_and_keeps_mail_with_its_account(
    state: &AppState,
    mut fixture: MailFixture,
) {
    let old_mail = send(&fixture, SALES, &[LOGISTICS], "Stays with account").await;
    let uri = format!("/api/v1/messages/{}", old_mail["id"]);
    let original = fixture.tokens[LOGISTICS].clone();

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

    sqlx::query("UPDATE dev_app_user SET email = 'renamed@amason.com' WHERE id = 11")
        .execute(&state.database)
        .await
        .unwrap();
    sqlx::query("UPDATE dev_app_user SET email = ? WHERE id = 12")
        .bind(LOGISTICS)
        .execute(&state.database)
        .await
        .unwrap();

    fixture.tokens.insert(LOGISTICS, original);
    assert_eq!(
        call(&fixture, Method::GET, &uri, Some(LOGISTICS), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&fixture, Method::GET, &uri, Some(ACCOUNTING), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

/// COM-04: what the IMAP reader hands over is delivered with the real lookups.
async fn incoming_mail_reaches_the_mailbox_in_its_plus_part(state: &AppState, base: &MailFixture) {
    // Runs after the COM-03 check, which registered PARTNER as a collaborator.
    clear(state).await;
    let transport = Arc::new(RecordingTransport::default());
    let shared = AppState::new(state.jwt.clone(), state.database.clone())
        .with_mail_transport(transport.clone());
    let sink = IncomingMail {
        service: shared.mail.clone(),
        internal_domain: "amason.com".to_owned(),
        storage: shared.document_storage.clone(),
    };
    let mut sales_live = shared.events.notifications().subscribe(10);
    // Two more employees: one whose address is forged, one who really writes.
    let mut tokens = base.tokens.clone();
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
        tokens.insert(email, state.jwt.issue(id, Purpose::Access).unwrap());
    }
    let router = MailFixture {
        router: app(shared),
        tokens,
    };
    let incoming = |from: &str, authenticated: bool| InboundMail {
        id: 1,
        from: from.to_owned(),
        recipients: vec!["amason.project+sales@gmail.com".to_owned()],
        subject: "Re: Offer".to_owned(),
        body: "Deal".to_owned(),
        attachments: Vec::new(),
        authenticated,
        checks: "mx.google.com: dmarc=fail".to_owned(),
    };

    let cases = [
        ("sales", PARTNER, true, Delivery::Delivered),
        // Only an active employee or admin has a mailbox.
        ("nobody", PARTNER, true, Delivery::UnknownMailbox),
        ("partner", LOGISTICS, true, Delivery::UnknownMailbox),
        // Anyone outside may write in, even when Gmail could not vouch for
        // them, such as a Google Workspace school account (issue 197).
        ("sales", "stranger@example.com", false, Delivery::Delivered),
        // A forged From naming a registered user is delivered, but not as them.
        ("sales", PURCHASING, false, Delivery::Delivered),
        (
            "sales",
            "unknown-mailbox@amason.com",
            false,
            Delivery::Delivered,
        ),
        // An authenticated registered user is delivered as that user.
        ("sales", SUPPORT, true, Delivery::Delivered),
    ];
    for (mailbox, from, authenticated, expected) in cases {
        let delivery = sink
            .deliver(mailbox, &incoming(from, authenticated))
            .await
            .unwrap();
        assert_eq!(delivery, expected, "{mailbox} from {from}");
    }

    let (_, inbox) = call(&router, Method::GET, "/api/v1/messages", Some(SALES), None).await;
    let inbox = inbox.as_array().unwrap();
    assert_eq!(inbox.len(), 5, "{inbox:?}");
    // Each delivered message was announced to the mailbox owner, once.
    let mut announced = Vec::new();
    while let Ok(Ok(notification)) =
        tokio::time::timeout(Duration::from_millis(200), sales_live.next()).await
    {
        assert_eq!(notification.kind, NotificationKind::MailReceived);
        announced.push(notification.id);
    }
    let mut stored: Vec<u64> = inbox.iter().map(|m| m["id"].as_u64().unwrap()).collect();
    stored.sort_unstable();
    announced.sort_unstable();
    assert_eq!(announced, stored);
    for (from, origin) in [
        (PARTNER, "verified"),
        ("stranger@example.com", "unverified"),
        (PURCHASING, "unverified_identity"),
        ("unknown-mailbox@amason.com", "unverified_identity"),
        (SUPPORT, "verified"),
    ] {
        let row = inbox.iter().find(|row| row["from"] == from).unwrap();
        assert_eq!(row["inbound_origin"], origin, "{from}");
        let path = format!("/api/v1/messages/{}", row["id"]);
        let (status, detail) = call(&router, Method::GET, &path, Some(SALES), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(detail["inbound_origin"], origin, "{from}");
    }
    let senders: Vec<&str> = inbox.iter().map(|m| m["from"].as_str().unwrap()).collect();
    for sender in [PARTNER, "stranger@example.com", PURCHASING, SUPPORT] {
        assert!(senders.contains(&sender), "{sender}: {senders:?}");
    }
    assert!(
        inbox
            .iter()
            .all(|m| m["subject"] == "Re: Offer" && m["read"] == false)
    );

    // Mail from someone without an account, or that Gmail did not
    // authenticate, belongs to no one's sent folder. Only the authenticated
    // registered sender gets it there.
    for (user, expected) in [(SALES, 0), (PURCHASING, 0), (SUPPORT, 1)] {
        let (_, sent) = call(
            &router,
            Method::GET,
            "/api/v1/messages?folder=sent",
            Some(user),
            None,
        )
        .await;
        assert_eq!(sent.as_array().unwrap().len(), expected, "{user}: {sent:?}");
    }
    // COM-08: a sender without an account keeps only the address it wrote.
    let rows: Vec<(Option<i32>, Option<String>)> =
        sqlx::query_as("SELECT sender_id, sender_email FROM dev_message ORDER BY id")
            .fetch_all(&state.database)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            (Some(13), None),
            (None, Some("stranger@example.com".to_owned())),
            (None, Some(PURCHASING.to_owned())),
            (None, Some("unknown-mailbox@amason.com".to_owned())),
            (Some(16), None),
        ]
    );
    // Only its recipient can open it, not the user the forged From names.
    for from in ["stranger@example.com", PURCHASING] {
        let id = inbox.iter().find(|m| m["from"] == from).unwrap()["id"].clone();
        let message_uri = format!("/api/v1/messages/{id}");
        for (user, expected) in [(SALES, StatusCode::OK), (PURCHASING, StatusCode::NOT_FOUND)] {
            let (status, _) = call(&router, Method::GET, &message_uri, Some(user), None).await;
            assert_eq!(status, expected, "{from} read by {user}");
        }
    }

    // Receiving from anyone does not open sending: a reply to them is refused.
    let (status, error) = call(
        &router,
        Method::POST,
        "/api/v1/messages",
        Some(SALES),
        Some(json!({ "to": ["stranger@example.com"], "subject": "Re: Re: Offer", "body": "Hi" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "RECIPIENT_NOT_COLLABORATOR");
    assert!(transport.sent().is_empty());
}
