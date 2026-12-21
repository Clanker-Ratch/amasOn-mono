use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use domain::{
    http::ApiErrorBody,
    jwt::{ACCESS_SECONDS, AccessGrant, AccountKind, Jwt, Purpose, REFRESH_SECONDS},
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;

use domain::tables::sql;

use crate::{authorization::employee_grant, credentials::authenticate_account};

pub const LOCK_MINUTES: u16 = 15;
const REFRESH_COOKIE: &str = "amason_refresh";
pub const REFRESH_PATH: &str = "/api/v1/auth/refresh";

#[derive(Clone)]
struct SessionState {
    database: MySqlPool,
    jwt: Jwt,
}

/// The routes that only require the authentication database.
pub fn routes<S: Clone + Send + Sync + 'static>(database: MySqlPool, jwt: Jwt) -> Router<S> {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .with_state(SessionState { database, jwt })
}

#[derive(Debug)]
pub enum SessionError {
    InvalidRequest,
    Unauthenticated,
    Internal(&'static str),
}

impl IntoResponse for SessionError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "Invalid request",
            ),
            Self::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHENTICATED",
                "missing or unknown user",
            ),
            Self::Internal(detail) => {
                eprintln!("internal error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "internal error",
                )
            }
        };
        (
            status,
            Json(ApiErrorBody {
                code,
                message: message.into(),
            }),
        )
            .into_response()
    }
}

/// The web and the driver PWA are the same browser application, so the
/// cookie flow is the default; `mobile` is for clients that are not a browser.
#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Client {
    Mobile,
    #[default]
    Web,
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
    #[serde(default)]
    client: Client,
}

#[derive(Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub expires_in: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

async fn login(
    State(state): State<SessionState>,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Response, SessionError> {
    let Json(request) = request.map_err(|_| SessionError::InvalidRequest)?;
    let email = request.email.trim();
    let valid_email = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    });
    if email.len() > 150
        || !valid_email
        || email.chars().any(|c| c.is_whitespace() || c.is_control())
        || request.password.is_empty()
        || request.password.len() > 1024
    {
        return Err(SessionError::InvalidRequest);
    }

    let Some((user_id, account)) =
        authenticate_account(&state.database, email, request.password, LOCK_MINUTES)
            .await
            .map_err(|_| SessionError::Internal("Account authentication failed"))?
    else {
        // A wrong password of a known account is written to the log; an
        // unknown email has no user to attach the entry to.
        if let Ok(Some(id)) = sqlx::query_scalar::<_, i32>(&sql(
            "SELECT id FROM {prefix}app_user WHERE email = ? AND active = 1",
        ))
        .bind(email)
        .fetch_optional(&state.database)
        .await
        {
            audit_session(&state.database, id, "login_failed", "login_failed").await;
        }
        return Err(SessionError::Unauthenticated);
    };
    audit_session(&state.database, user_id, "login", "login").await;

    let access_token = issue_access(&state.database, &state.jwt, user_id, account).await?;
    let refresh_token = state
        .jwt
        .issue_for(user_id, Purpose::Refresh, account)
        .map_err(|_| SessionError::Internal("Refresh token issuance failed"))?;
    let mut headers = no_store();
    let refresh_token = match request.client {
        Client::Mobile => Some(refresh_token),
        Client::Web => {
            let cookie = format!(
                "{REFRESH_COOKIE}={refresh_token}; Path={REFRESH_PATH}; Max-Age={REFRESH_SECONDS}; HttpOnly; Secure; SameSite=Strict"
            );
            headers.insert(
                header::SET_COOKIE,
                HeaderValue::from_str(&cookie)
                    .map_err(|_| SessionError::Internal("Refresh cookie construction failed"))?,
            );
            None
        }
    };

    Ok((
        headers,
        Json(Tokens {
            access_token,
            expires_in: ACCESS_SECONDS,
            refresh_token,
        }),
    )
        .into_response())
}

/// Writes the start, the failure or the end of a session in the audit log
/// (action `login`, `login_failed`, or `update` for a logout, with the event in
/// `data_after`). The enum of `action` has no logout value, and a script to
/// add one would have to run before this code. A failure to write is logged
/// and never blocks the login.
async fn audit_session(database: &MySqlPool, user_id: i32, action: &str, event: &str) {
    let data = format!("{{\"event\":\"{event}\"}}");
    let written = sqlx::query(&sql(
        "INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_before, data_after, occurred_at)
         VALUES (?, ?, 'session', ?, NULL, ?, UTC_TIMESTAMP(3))",
    ))
    .bind(user_id)
    .bind(action)
    .bind(user_id)
    .bind(data)
    .execute(database)
    .await;
    if let Err(error) = written {
        eprintln!("session audit not written: {error}");
    }
}

pub async fn issue_access(
    database: &MySqlPool,
    jwt: &Jwt,
    user_id: i32,
    account: AccountKind,
) -> Result<String, SessionError> {
    let grant_checked_at = domain::jwt::now();
    let grant = if account == AccountKind::Employee {
        employee_grant(database, user_id)
            .await
            .map_err(|_| SessionError::Internal("Employee permissions lookup failed"))?
            .ok_or(SessionError::Unauthenticated)?
    } else {
        AccessGrant::default()
    };
    jwt.issue_access(user_id, account, grant, grant_checked_at)
        .map_err(|_| SessionError::Internal("Access token issuance failed"))
}

/// Deletes the refresh cookie. The access token expires on its own.
async fn logout(
    State(state): State<SessionState>,
    request: HeaderMap,
) -> Result<Response, SessionError> {
    // The web sends its access token, which tells whose session ends. A call
    // without a valid token still clears the cookie but leaves no entry.
    let user = request
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|token| state.jwt.verify(token))
        .filter(|session| session.purpose == Purpose::Access)
        .map(|session| session.user_id);
    if let Some(user_id) = user {
        audit_session(&state.database, user_id, "update", "logout").await;
    }
    let mut headers = no_store();
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{REFRESH_COOKIE}=; Path={REFRESH_PATH}; Max-Age=0; HttpOnly; Secure; SameSite=Strict"
        ))
        .map_err(|_| SessionError::Internal("Refresh cookie construction failed"))?,
    );
    Ok((StatusCode::NO_CONTENT, headers).into_response())
}

pub fn refresh_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(name, token)| (name == REFRESH_COOKIE).then_some(token))
}

pub fn no_store() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers
}
