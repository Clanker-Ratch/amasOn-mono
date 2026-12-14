//! Who is calling the API.
//!
//! TODO(#14): this is a development stand-in until the login (USR-01) exists.
//! The caller says who they are in the `X-User-Email` header and the API
//! trusts it, so anyone can act as any listed employee. It must not be
//! deployed. USR-01 replaces `CurrentUser` with JWT validation and
//! `UserDirectory` with the user table; the modules that use them stay as
//! they are.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::AppState;
use crate::error::AppError;

mod permissions;

pub use permissions::{EmployeeAccess, RequirePermission, RoutePermission};

/// Header that names the caller until JWT exists.
pub const DEV_USER_HEADER: &str = "x-user-email";

/// The employee making the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentUser {
    /// Corporate email, lowercase.
    pub email: String,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let email = parts
            .headers
            .get(DEV_USER_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.trim().to_lowercase())
            .ok_or(AppError::Unauthenticated)?;
        if !state.users.contains(&email) {
            return Err(AppError::Unauthenticated);
        }
        Ok(Self { email })
    }
}

/// The employees the API knows about.
#[derive(Debug, Clone)]
pub struct UserDirectory {
    emails: Vec<String>,
}

impl UserDirectory {
    /// One made-up employee per department, as the provisional seed data
    /// (BD-02) will have.
    pub fn sample() -> Self {
        let departments = [
            "purchasing",
            "sales",
            "accounting",
            "administration",
            "logistics",
            "delivery",
        ];
        Self {
            emails: departments
                .iter()
                .map(|department| format!("{department}@amason.com"))
                .collect(),
        }
    }

    pub fn contains(&self, email: &str) -> bool {
        self.emails.iter().any(|known| known == email)
    }
}
