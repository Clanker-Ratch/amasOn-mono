//! A login, a failed login and a logout go to the audit log (#540). The
//! routes belong to the authentication service, which does not touch the
//! audit table (ADR 0009), so this layer wraps them in the API and writes the
//! entry from what the request and the response say.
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
    response::Response,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{AppState, jwt::Purpose, tables::sql};

/// A login request is a short JSON object.
const MAX_BODY: usize = 4 * 1024;

#[derive(Deserialize)]
struct Credentials {
    email: String,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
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
            .filter(|session| session.purpose == Purpose::Access)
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

    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
        return Response::builder()
            .status(StatusCode::PAYLOAD_TOO_LARGE)
            .body(Body::empty())
            .expect("an empty response is valid");
    };
    let email = serde_json::from_slice::<Credentials>(&bytes)
        .ok()
        .map(|credentials| credentials.email.trim().to_owned());
    let response = next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await;

    match response.status() {
        StatusCode::OK => {
            let (parts, body) = response.into_parts();
            let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
                return Response::from_parts(parts, Body::empty());
            };
            let user = serde_json::from_slice::<Tokens>(&bytes)
                .ok()
                .and_then(|tokens| state.jwt.verify(&tokens.access_token))
                .map(|session| session.user_id);
            if let Some(user_id) = user {
                write(&state, user_id, "login", "login").await;
            }
            Response::from_parts(parts, Body::from(bytes))
        }
        StatusCode::UNAUTHORIZED => {
            if let Some(email) = email {
                let known = sqlx::query_scalar::<_, i32>(&sql(
                    "SELECT id FROM {prefix}app_user WHERE email = ? AND active = 1",
                ))
                .bind(email)
                .fetch_optional(&state.database)
                .await;
                if let Ok(Some(user_id)) = known {
                    write(&state, user_id, "login_failed", "login_failed").await;
                }
            }
            response
        }
        _ => response,
    }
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
