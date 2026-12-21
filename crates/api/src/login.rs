use auth_service::{
    authorization::{Profile, employee_grant, profile},
    sessions::{
        LOCK_MINUTES, LoginOutcome, LoginRequest, REFRESH_PATH, SessionError, Tokens, issue_access,
        log_in, no_store, refresh_cookie,
    },
};
use axum::{
    Json, Router,
    extract::{FromRequestParts, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    AppState,
    auth::{Account, access_session},
    auth_projection,
    credentials::{
        acceptable_new_password, account_email, account_services, active_collaborator,
        active_customer, active_employee, authenticate_account, hash_password, set_password,
    },
    error::AppError,
    jwt::{ACCESS_SECONDS, AccountKind, Purpose},
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route(REFRESH_PATH, post(refresh))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/password", post(change_password))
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

struct AuthAccount {
    id: i32,
    kind: AccountKind,
}

impl AuthAccount {
    fn user_id(&self) -> i32 {
        self.id
    }
}

impl FromRequestParts<AppState> for AuthAccount {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = access_session(&parts.headers, state)?;
        if !state.auth_only {
            let account = Account::from_request_parts(parts, state).await?;
            return Ok(Self {
                id: account.user_id(),
                kind: session.account,
            });
        }
        let lookup_failed = |_| AppError::Internal("Account session lookup failed".into());
        let id = session.user_id;
        let active = match session.account {
            AccountKind::Employee => active_employee(&state.database, id)
                .await
                .map_err(lookup_failed)?,
            AccountKind::Customer => {
                let profile = profile(&state.database, id).await.map_err(lookup_failed)?;
                profile.is_some_and(|profile| profile.kind == "customer")
                    && auth_projection::get(&state.database, id)
                        .await
                        .map_err(lookup_failed)?
                        .customer_active
            }
            AccountKind::Collaborator => active_collaborator(&state.database, id)
                .await
                .map_err(lookup_failed)?,
        };
        if active {
            Ok(Self {
                id,
                kind: session.account,
            })
        } else {
            Err(AppError::Unauthenticated)
        }
    }
}

/// Logs in and writes the login, or the failed attempt on a known account,
/// to the audit log, which records everyone except customers (PO,
/// 2026-12-21). Attempts with an unknown email are not recorded: the email
/// box may hold a password typed in the wrong place.
async fn login(
    State(state): State<AppState>,
    request: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Response, AppError> {
    match log_in(&state.database, &state.jwt, request).await? {
        LoginOutcome::LoggedIn(user_id, account, response) => {
            record_login(&state, user_id, account, "login").await?;
            Ok(response)
        }
        LoginOutcome::Rejected(account) => {
            if let Some((user_id, account)) = account {
                record_login(&state, user_id, account, "login_failed").await?;
            }
            Err(AppError::Unauthenticated)
        }
    }
}

async fn record_login(
    state: &AppState,
    user_id: i32,
    account: AccountKind,
    action: &str,
) -> Result<(), AppError> {
    if !audited(state, user_id, account).await? {
        return Ok(());
    }
    let failed = |_| AppError::Internal("Login audit failed".into());
    let mut tx = state.database.begin().await.map_err(failed)?;
    crate::audit::record_auth(
        state,
        &mut tx,
        user_id,
        action,
        "user",
        user_id,
        (None, None),
    )
    .await?;
    tx.commit().await.map_err(failed)
}

/// Whether the account's activity goes to the audit log: employees, the
/// administrator and collaborators. A customer account that holds a driver,
/// pickup point or seller service is a collaborator too.
async fn audited(state: &AppState, user_id: i32, account: AccountKind) -> Result<bool, AppError> {
    if account != AccountKind::Customer {
        return Ok(true);
    }
    let lookup_failed = |_| AppError::Internal("Account services lookup failed".into());
    let services = if state.auth_only {
        auth_projection::get(&state.database, user_id)
            .await
            .map_err(lookup_failed)?
            .services()
    } else {
        account_services(&state.database, user_id)
            .await
            .map_err(lookup_failed)?
    };
    Ok(!services.is_empty())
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
        AccountKind::Customer if state.auth_only => {
            auth_projection::get(&state.database, session.user_id)
                .await
                .map_err(lookup_failed)?
                .customer_active
        }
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

    let access_token = issue_access(
        &state.database,
        &state.jwt,
        session.user_id,
        session.account,
    )
    .await?;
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

/// The caller and the permission codes their roles grant, with the same
/// department rules that `EmployeeAccess::allows` applies. An administrator
/// gets every code, because they pass every check. A customer or a
/// collaborator gets none: their views come from `services`.
async fn me(State(state): State<AppState>, caller: AuthAccount) -> Result<Response, AppError> {
    let lookup_failed = |_| AppError::Internal("Current user lookup failed".into());
    let Profile {
        id,
        email,
        name,
        department,
        is_department_head,
        kind,
    } = profile(&state.database, caller.user_id())
        .await
        .map_err(lookup_failed)?
        .ok_or(AppError::Unauthenticated)?;

    let permissions = if caller.kind == AccountKind::Employee {
        employee_grant(&state.database, id)
            .await
            .map_err(lookup_failed)?
            .ok_or(AppError::Unauthenticated)?
            .permissions
    } else {
        Vec::new()
    };

    let services = if state.auth_only {
        auth_projection::get(&state.database, id)
            .await
            .map_err(lookup_failed)?
            .services()
    } else {
        account_services(&state.database, id)
            .await
            .map_err(lookup_failed)?
    };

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
    caller: AuthAccount,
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
    let email = account_email(&state.database, user_id)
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
    set_password(&mut tx, user_id, &hash)
        .await
        .map_err(failed)?;
    // The hash never goes to the audit log: only the fact that it changed.
    // The log records everyone except customers.
    if caller.kind != AccountKind::Customer {
        crate::audit::record_auth(
            &state,
            &mut tx,
            user_id,
            "update",
            "user",
            user_id,
            (None, Some(json!({"password_changed": true}))),
        )
        .await?;
    }
    tx.commit().await.map_err(failed)?;
    Ok(StatusCode::NO_CONTENT)
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::InvalidRequest => Self::InvalidRequest("Invalid request".into()),
            SessionError::Unauthenticated => Self::Unauthenticated,
            SessionError::Internal(detail) => Self::Internal(detail.into()),
        }
    }
}
