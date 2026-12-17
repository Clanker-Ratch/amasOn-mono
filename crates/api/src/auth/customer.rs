use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::{CollaboratorAccess, EmployeeAccess, access_session};
use crate::{AppState, credentials::active_customer, error::AppError, jwt::AccountKind};

/// An active customer identified by an access JWT. Routes of the customer
/// area take this extractor, so a customer only ever reaches their own data:
/// handlers filter by `customer_id`, never by an ID the client sends.
pub struct CustomerAccess {
    pub user_id: i32,
    pub customer_id: i32,
}

impl FromRequestParts<AppState> for CustomerAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = access_session(&parts.headers, state)?;
        // An employee is authenticated, just not a customer: 403, not 401.
        if session.account != AccountKind::Customer {
            return Err(AppError::Forbidden);
        }
        let customer_id = active_customer(&state.database, session.user_id)
            .await
            .map_err(|_| AppError::Internal("Customer lookup failed".into()))?
            .ok_or(AppError::Unauthenticated)?;
        Ok(Self {
            user_id: session.user_id,
            customer_id,
        })
    }
}

/// Any logged-in account, for the few routes that serve every kind of user,
/// such as `/auth/me` and the password change.
pub enum Account {
    Employee(EmployeeAccess),
    Customer(CustomerAccess),
    Collaborator(CollaboratorAccess),
}

impl Account {
    pub fn user_id(&self) -> i32 {
        match self {
            Self::Employee(employee) => employee.user_id,
            Self::Customer(customer) => customer.user_id,
            Self::Collaborator(collaborator) => collaborator.user_id,
        }
    }
}

impl FromRequestParts<AppState> for Account {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        match access_session(&parts.headers, state)?.account {
            AccountKind::Customer => CustomerAccess::from_request_parts(parts, state)
                .await
                .map(Self::Customer),
            AccountKind::Collaborator => CollaboratorAccess::from_request_parts(parts, state)
                .await
                .map(Self::Collaborator),
            AccountKind::Employee => EmployeeAccess::from_request_parts(parts, state)
                .await
                .map(Self::Employee),
        }
    }
}
