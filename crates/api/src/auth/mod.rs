//! Identity verified through an access JWT: employees, customers and
//! collaborators.

use axum::extract::FromRequestParts;
use axum::http::{HeaderMap, header, request::Parts};

use crate::{
    AppState,
    error::AppError,
    jwt::{Purpose, Session},
    tables::sql,
};

mod collaborator;
mod customer;
mod driver;
mod permissions;

pub use collaborator::CollaboratorAccess;
pub use customer::{Account, CompanyAccess, CustomerAccess};
pub use driver::{DRIVE_ROUTES, DriverAccess};
pub use permissions::{EmployeeAccess, RequirePermission, RoutePermission};

/// Identity plus the current email for HTTP services that display it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentUser {
    pub id: i32,
    pub email: String,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let id = access_session(&parts.headers, state)?.user_id;
        let email: String = sqlx::query_scalar(
            &sql("SELECT email FROM {prefix}app_user WHERE id = ? AND active = 1 AND type IN ('employee', 'admin')"),
        )
        .bind(id)
        .fetch_optional(&state.database)
        .await
        .map_err(|_| AppError::Internal("Employee identity lookup failed".into()))?
        .ok_or(AppError::Unauthenticated)?;
        Ok(Self {
            id,
            email: email.to_lowercase(),
        })
    }
}

/// The user behind a valid access token, whatever its account kind, for
/// middleware that only needs to know who made the request.
pub(crate) fn access_user_id(headers: &HeaderMap, state: &AppState) -> Result<i32, AppError> {
    access_session(headers, state).map(|session| session.user_id)
}

pub(crate) fn access_session(headers: &HeaderMap, state: &AppState) -> Result<Session, AppError> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .and_then(|(_, token)| state.jwt.verify(token))
        .filter(|session| {
            session.purpose == Purpose::Access && !state.events.revocations().rejects(session)
        })
        .ok_or(AppError::Unauthenticated)
}
