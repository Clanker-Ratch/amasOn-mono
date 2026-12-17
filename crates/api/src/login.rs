use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    AppState,
    auth::Account,
    credentials::{
        acceptable_new_password, account_services, active_collaborator, active_customer,
        active_employee, authenticate_account, hash_password,
    },
    error::AppError,
    jwt::{ACCESS_SECONDS, AccountKind, Purpose, REFRESH_SECONDS},
    tables::sql,
};

const LOCK_MINUTES: u16 = 15;
const REFRESH_COOKIE: &str = "amason_refresh";
const REFRESH_PATH: &str = "/api/v1/auth/refresh";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route(REFRESH_PATH, post(refresh))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/password", post(change_password))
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

#[derive(Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

#[derive(Serialize)]
struct Me {
    id: i32,
    email: String,
    name: String,
    department: Option<String>,
    is_department_head: bool,
    #[serde(rename = "type")]
    kind: String,
    permissions: Vec<String>,
    /// The views besides management and the customer area that the account
    /// may open: `driver`, `pickup_point` and `seller`.
    services: Vec<&'static str>,
}

#[derive(Serialize)]
struct Tokens {
    access_token: String,
    expires_in: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
}

async fn login(
    State(state): State<AppState>,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Response, AppError> {
    let Json(request) = request.map_err(|_| AppError::InvalidRequest("Invalid request".into()))?;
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
        return Err(AppError::InvalidRequest("Invalid request".into()));
    }

    let (user_id, account) =
        authenticate_account(&state.database, email, request.password, LOCK_MINUTES)
            .await
            .map_err(|_| AppError::Internal("Account authentication failed".into()))?
            .ok_or(AppError::Unauthenticated)?;

    let access_token = state
        .jwt
        .issue_for(user_id, Purpose::Access, account)
        .map_err(|_| AppError::Internal("Access token issuance failed".into()))?;
    let refresh_token = state
        .jwt
        .issue_for(user_id, Purpose::Refresh, account)
        .map_err(|_| AppError::Internal("Refresh token issuance failed".into()))?;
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
                    .map_err(|_| AppError::Internal("Refresh cookie construction failed".into()))?,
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
) -> Result<Response, AppError> {
    let request = request.map_err(|_| AppError::InvalidRequest("Invalid request".into()))?;
    let token = request
        .as_ref()
        .map(|body| body.refresh_token.as_str())
        .or_else(|| refresh_cookie(&headers))
        .ok_or(AppError::Unauthenticated)?;
    let session = state
        .jwt
        .verify(token)
        .filter(|session| session.purpose == Purpose::Refresh)
        .ok_or(AppError::Unauthenticated)?;

    // The account must still exist as the kind the token says it is.
    let lookup_failed = |_| AppError::Internal("Account session lookup failed".into());
    let active = match session.account {
        AccountKind::Employee => active_employee(&state.database, session.user_id)
            .await
            .map_err(lookup_failed)?,
        AccountKind::Customer => active_customer(&state.database, session.user_id)
            .await
            .map_err(lookup_failed)?
            .is_some(),
        AccountKind::Collaborator => active_collaborator(&state.database, session.user_id)
            .await
            .map_err(lookup_failed)?,
    };
    if !active {
        return Err(AppError::Unauthenticated);
    }

    let access_token = state
        .jwt
        .issue_for(session.user_id, Purpose::Access, session.account)
        .map_err(|_| AppError::Internal("Access token issuance failed".into()))?;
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

/// Deletes the refresh cookie. The access token expires on its own.
async fn logout() -> Result<Response, AppError> {
    let mut headers = no_store();
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{REFRESH_COOKIE}=; Path={REFRESH_PATH}; Max-Age=0; HttpOnly; Secure; SameSite=Strict"
        ))
        .map_err(|_| AppError::Internal("Refresh cookie construction failed".into()))?,
    );
    Ok((StatusCode::NO_CONTENT, headers).into_response())
}

/// The caller and the permission codes their roles grant, with the same
/// department rules that `EmployeeAccess::allows` applies. An administrator
/// gets every code, because they pass every check. A customer or a
/// collaborator gets none: their views come from `services`.
async fn me(State(state): State<AppState>, caller: Account) -> Result<Response, AppError> {
    let lookup_failed = |_| AppError::Internal("Current user lookup failed".into());
    let (id, email, name, department, is_department_head, kind) =
        sqlx::query_as::<_, (i32, String, String, Option<String>, bool, String)>(&sql(
            "SELECT u.id, u.email, u.name, d.name, u.is_department_head, CAST(u.type AS CHAR)
             FROM {prefix}app_user AS u
             LEFT JOIN {prefix}department AS d ON d.id = u.department_id
             WHERE u.id = ? AND u.active = 1 AND u.type IN ('employee', 'admin', 'customer', 'collaborator')",
        ))
        .bind(caller.user_id())
        .fetch_optional(&state.database)
        .await
        .map_err(lookup_failed)?
        .ok_or(AppError::Unauthenticated)?;
    let permissions = if !matches!(caller, Account::Employee(_)) {
        Vec::new()
    } else {
        sqlx::query_scalar(&sql(
            "SELECT DISTINCT p.code FROM {prefix}app_user AS employee
         JOIN {prefix}user_role AS ur ON ur.user_id = employee.id
         JOIN {prefix}role AS r ON r.id = ur.role_id
         JOIN {prefix}role_permission AS rp ON rp.role_id = r.id
         JOIN {prefix}permission AS p ON p.id = rp.permission_id
         WHERE employee.id = ?
             AND (r.department_id IS NULL OR r.department_id = employee.department_id)
             AND (p.department_id IS NULL OR p.department_id = employee.department_id)
         UNION
         SELECT p.code FROM {prefix}permission AS p
         WHERE ? = 'admin'
         ORDER BY code",
        ))
        .bind(id)
        .bind(&kind)
        .fetch_all(&state.database)
        .await
        .map_err(lookup_failed)?
    };
    let services = account_services(&state.database, id)
        .await
        .map_err(lookup_failed)?;

    Ok((
        no_store(),
        Json(Me {
            id,
            email: email.to_lowercase(),
            name,
            department,
            is_department_head,
            kind,
            permissions,
            services,
        }),
    )
        .into_response())
}

/// Changes the caller's own password. The current one is checked through
/// the login path, so wrong guesses here also count towards the lock.
async fn change_password(
    State(state): State<AppState>,
    caller: Account,
    request: Result<Json<PasswordChange>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Json(request) = request.map_err(|_| AppError::InvalidRequest("Invalid request".into()))?;
    if request.current_password.is_empty() || request.current_password.len() > 1024 {
        return Err(AppError::InvalidRequest("Invalid request".into()));
    }
    if !acceptable_new_password(&request.new_password) {
        return Err(AppError::Unprocessable {
            code: "WEAK_PASSWORD",
            message: "The new password needs at least 10 characters".into(),
        });
    }

    let failed = |_| AppError::Internal("Password change failed".into());
    let user_id = caller.user_id();
    let email: String = sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id = ?"))
        .bind(user_id)
        .fetch_one(&state.database)
        .await
        .map_err(failed)?;
    let verified = authenticate_account(
        &state.database,
        &email,
        request.current_password,
        LOCK_MINUTES,
    )
    .await
    .map_err(failed)?;
    if verified.map(|(id, _)| id) != Some(user_id) {
        // 422 rather than 401, so a client does not take a typo for an
        // expired session and log the user out.
        return Err(AppError::Unprocessable {
            code: "WRONG_PASSWORD",
            message: "The current password is not correct".into(),
        });
    }

    let hash = hash_password(request.new_password).await.map_err(failed)?;
    let mut tx = state.database.begin().await.map_err(failed)?;
    sqlx::query(&sql(
        "UPDATE {prefix}app_user SET password_hash = ?, updated_at = UTC_TIMESTAMP() WHERE id = ?",
    ))
    .bind(hash)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    // The hash never goes to the audit log: only the fact that it changed.
    // The log records everyone except customers.
    if !matches!(caller, Account::Customer(_)) {
        crate::audit::record(
            &mut tx,
            user_id,
            "update",
            "user",
            user_id,
            None,
            Some(json!({"password_changed": true})),
        )
        .await?;
    }
    tx.commit().await.map_err(failed)?;
    Ok(StatusCode::NO_CONTENT)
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
