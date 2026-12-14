use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    credentials::{active_employee, authenticate_employee},
    jwt::{ACCESS_SECONDS, Purpose, REFRESH_SECONDS},
};

const LOCK_MINUTES: u16 = 15;
const REFRESH_COOKIE: &str = "amason_refresh";
const REFRESH_PATH: &str = "/api/v1/auth/refresh";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route(REFRESH_PATH, post(refresh))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Client {
    #[default]
    Mobile,
    Web,
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
    #[serde(default)]
    client: Client,
}

#[derive(Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

#[derive(Serialize)]
struct Tokens {
    access_token: String,
    expires_in: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
}

enum LoginError {
    BadRequest,
    Rejected,
    Internal,
}

impl IntoResponse for LoginError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::BadRequest => (
                StatusCode::BAD_REQUEST,
                "PETICION_INVALIDA",
                "Invalid request",
            ),
            Self::Rejected => (
                StatusCode::UNAUTHORIZED,
                "NO_AUTENTICADO",
                "Authentication failed",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "ERROR_INTERNO",
                "Authentication could not be completed",
            ),
        };
        (
            status,
            Json(serde_json::json!({ "codigo": code, "mensaje": message })),
        )
            .into_response()
    }
}

async fn login(
    State(state): State<AppState>,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Response, LoginError> {
    let Json(request) = request.map_err(|_| LoginError::BadRequest)?;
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
        return Err(LoginError::BadRequest);
    }

    let user_id = authenticate_employee(&state.database, email, request.password, LOCK_MINUTES)
        .await
        .map_err(|_| LoginError::Internal)?
        .ok_or(LoginError::Rejected)?;

    let access_token = state
        .jwt
        .issue(user_id, Purpose::Access)
        .map_err(|_| LoginError::Internal)?;
    let refresh_token = state
        .jwt
        .issue(user_id, Purpose::Refresh)
        .map_err(|_| LoginError::Internal)?;
    let mut headers = no_store();
    let refresh_token = match request.client {
        Client::Mobile => Some(refresh_token),
        Client::Web => {
            let cookie = format!(
                "{REFRESH_COOKIE}={refresh_token}; Path={REFRESH_PATH}; Max-Age={REFRESH_SECONDS}; HttpOnly; Secure; SameSite=Strict"
            );
            headers.insert(
                header::SET_COOKIE,
                HeaderValue::from_str(&cookie).map_err(|_| LoginError::Internal)?,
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

async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Result<Option<Json<RefreshRequest>>, JsonRejection>,
) -> Result<Response, LoginError> {
    let request = request.map_err(|_| LoginError::BadRequest)?;
    let token = request
        .as_ref()
        .map(|body| body.refresh_token.as_str())
        .or_else(|| refresh_cookie(&headers))
        .ok_or(LoginError::Rejected)?;
    let session = state
        .jwt
        .verify(token)
        .filter(|session| session.purpose == Purpose::Refresh)
        .ok_or(LoginError::Rejected)?;

    if !active_employee(&state.database, session.user_id)
        .await
        .map_err(|_| LoginError::Internal)?
    {
        return Err(LoginError::Rejected);
    }

    let access_token = state
        .jwt
        .issue(session.user_id, Purpose::Access)
        .map_err(|_| LoginError::Internal)?;
    Ok((
        no_store(),
        Json(Tokens {
            access_token,
            expires_in: ACCESS_SECONDS,
            refresh_token: None,
        }),
    )
        .into_response())
}

fn refresh_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(name, token)| (name == REFRESH_COOKIE).then_some(token))
}

fn no_store() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers
}
