//! A failed login and a logout go to the audit log (#540); the successful
//! login is written by the login route. Customers are never recorded (AUD-03). The logout belongs to the
//! authentication service, which does not touch the audit table (ADR 0009),
//! so this layer wraps the routes in the API and writes the entry from what
//! the request and the response say.
//!
//! The `action` enum has no logout value, and a script to add one would have
//! to run before this code: a logout is an `update` on the entity `session`
//! with `{"event":"logout"}` in `data_after`. A wrong password for an unknown
//! email has no user to attach to and is not written. A failure to write is
//! logged and never changes the answer of the login.

use axum::{
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    error::AppError,
    jwt::{AccountKind, Purpose},
    tables::sql,
};

/// The body limit the login route has anyway (Axum's default). Reading less
/// here answered a larger body before the client had sent it, and the client
/// saw the connection end instead of an answer (#571); a lower limit here than
/// in the route would also let a padded login skip the audit.
const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
struct Credentials {
    email: String,
}

pub(crate) async fn audit_sessions(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    if path.ends_with("/auth/logout") {
        let user = request
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .and_then(|token| state.jwt.verify(token))
            .filter(|session| {
                session.purpose == Purpose::Access && session.account != AccountKind::Customer
            })
            .map(|session| session.user_id);
        let response = next.run(request).await;
        if let Some(user_id) = user {
            write(&state, user_id, "update", "logout").await;
        }
        return response;
    }
    if !path.ends_with("/auth/login") {
        return next.run(request).await;
    }

    // The successful login is written by the login route itself. A wrong
    // password needs the email of the request, so the body is read here and
    // handed on again.
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
        return AppError::TooLarge {
            code: "REQUEST_TOO_LARGE",
            message: "the request body is too large",
        }
        .into_response();
    };
    let email = serde_json::from_slice::<Credentials>(&bytes)
        .ok()
        .map(|credentials| credentials.email.trim().to_owned());
    let response = next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await;

    if response.status() == StatusCode::UNAUTHORIZED
        && let Some(email) = email
    {
        let known = sqlx::query_scalar::<_, i32>(&sql("SELECT id FROM {prefix}app_user
             WHERE email = ? AND active = 1 AND type <> 'customer'"))
        .bind(email)
        .fetch_optional(&state.database)
        .await;
        if let Ok(Some(user_id)) = known {
            write(&state, user_id, "login_failed", "login_failed").await;
        }
    }
    response
}

async fn write(state: &AppState, user_id: i32, action: &str, event: &str) {
    let written = async {
        let mut tx = state.database.begin().await.ok()?;
        super::record_auth(
            state,
            &mut tx,
            user_id,
            action,
            "session",
            user_id,
            (None, Some(json!({ "event": event }) as Value)),
        )
        .await
        .ok()?;
        tx.commit().await.ok()
    }
    .await;
    if written.is_none() {
        eprintln!("session audit not written");
    }
}
