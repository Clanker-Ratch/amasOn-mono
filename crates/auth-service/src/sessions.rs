use axum::{
    Json, Router,
    extract::rejection::JsonRejection,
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

use crate::{
    authorization::employee_grant,
    credentials::{authenticate_account, authenticate_employee},
};

pub const LOCK_MINUTES: u16 = 15;
const REFRESH_COOKIE: &str = "amason_refresh";
pub const REFRESH_PATH: &str = "/api/v1/auth/refresh";

/// The routes that only require the authentication database. The login
/// route lives in the API, which writes it to the audit log (see [`log_in`]).
pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route("/api/v1/auth/logout", post(logout))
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

/// The domains of staff addresses: `ana` and `ana@<mail domain>` both mean
/// `ana@<internal domain>`, the address in the database (#551).
pub struct StaffDomains {
    /// `MAIL_INTERNAL_DOMAIN`, `amason.com` by default.
    pub internal: String,
    /// `MAIL_PUBLIC_DOMAIN`: `amas0n.me` in prod, `dev.amas0n.me` in dev.
    pub public: Option<String>,
}

impl StaffDomains {
    pub fn from_env() -> Self {
        let var = |name| {
            std::env::var(name)
                .ok()
                .map(|value| value.trim().to_lowercase())
                .filter(|value| !value.is_empty())
        };
        Self {
            internal: var("MAIL_INTERNAL_DOMAIN").unwrap_or_else(|| "amason.com".to_owned()),
            public: var("MAIL_PUBLIC_DOMAIN"),
        }
    }
}

/// The database address of a staff login written as a user name or as the
/// mail server address, or `None` for anything else (then it is an email).
pub fn staff_email(login: &str, domains: &StaffDomains) -> Option<String> {
    let login = login.trim().to_lowercase();
    let name = match login.rsplit_once('@') {
        None => login.as_str(),
        Some((name, domain)) if domains.public.as_deref() == Some(domain) => name,
        Some(_) => return None,
    };
    let valid = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    valid.then(|| format!("{name}@{}", domains.internal))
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
pub struct LoginRequest {
    /// An email, or the user name of an employee or administrator (#551).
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

/// Checks the credentials and builds the answer of `POST /auth/login`. It
/// also returns who logged in, so the caller can record it.
pub async fn log_in(
    database: &MySqlPool,
    jwt: &Jwt,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<(i32, AccountKind, Response), SessionError> {
    let Json(request) = request.map_err(|_| SessionError::InvalidRequest)?;
    let email = request.email.trim();
    let valid_email = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    });
    let staff = staff_email(email, &StaffDomains::from_env());
    if email.len() > 150
        || !(valid_email || staff.is_some())
        || email.chars().any(|c| c.is_whitespace() || c.is_control())
        || request.password.is_empty()
        || request.password.len() > 1024
    {
        return Err(SessionError::InvalidRequest);
    }

    let failed = |_| SessionError::Internal("Account authentication failed");
    let (user_id, account) = match staff {
        // A user name only opens staff accounts: customers log in with their
        // own email, which is not in the company domain.
        Some(email) => authenticate_employee(database, &email, request.password, LOCK_MINUTES)
            .await
            .map_err(failed)?
            .map(|id| (id, AccountKind::Employee)),
        None => authenticate_account(database, email, request.password, LOCK_MINUTES)
            .await
            .map_err(failed)?,
    }
    .ok_or(SessionError::Unauthenticated)?;

    let access_token = issue_access(database, jwt, user_id, account).await?;
    let refresh_token = jwt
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

    let response = (
        headers,
        Json(Tokens {
            access_token,
            expires_in: ACCESS_SECONDS,
            refresh_token,
        }),
    )
        .into_response();
    Ok((user_id, account, response))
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
async fn logout() -> Result<Response, SessionError> {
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

#[cfg(test)]
mod staff_login_tests {
    use super::*;

    #[test]
    fn user_names_and_mail_addresses_become_database_addresses() {
        let domains = StaffDomains {
            internal: "amason.com".to_owned(),
            public: Some("dev.amas0n.me".to_owned()),
        };
        let email = |login| staff_email(login, &domains);
        assert_eq!(email(" Ana "), Some("ana@amason.com".to_owned()));
        assert_eq!(email("ana.ruiz"), Some("ana.ruiz@amason.com".to_owned()));
        assert_eq!(
            email("Ana@Dev.Amas0n.me"),
            Some("ana@amason.com".to_owned())
        );
        // Any other email is used as it is, customers' included.
        assert_eq!(email("ana@amason.com"), None);
        assert_eq!(email("ana@gmail.com"), None);
        for invalid in ["", ".ana", "ana.", "a b", "ana%x", "@dev.amas0n.me"] {
            assert_eq!(email(invalid), None, "{invalid}");
        }
    }
}
