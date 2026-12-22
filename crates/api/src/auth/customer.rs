use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::{CollaboratorAccess, EmployeeAccess, access_session};
use crate::{
    AppState, credentials::active_customer, error::AppError, jwt::AccountKind, tables::sql,
};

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

/// An active customer of type `company` that administration has approved to
/// send parcels from its own systems and pay them by invoice. Anyone can sign
/// up as a company, so the type alone is not enough. Unlike
/// [`CustomerAccess`], a deactivated customer gets 403 and not 401: the client
/// is a program, and logging in again would not help it.
pub struct CompanyAccess {
    pub user_id: i32,
    pub customer_id: i32,
}

impl FromRequestParts<AppState> for CompanyAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = access_session(&parts.headers, state)?;
        if session.account != AccountKind::Customer {
            return Err(AppError::Forbidden);
        }
        let customer_id = sqlx::query_scalar(&sql("SELECT c.id FROM {prefix}customer AS c
             JOIN {prefix}app_user AS u ON u.id = c.user_id
             WHERE u.id = ? AND u.active = 1 AND u.type = 'customer'
               AND c.active = 1 AND c.type = 'company' AND c.billing_approved = 1"))
        .bind(session.user_id)
        .fetch_optional(&state.database)
        .await
        .map_err(|_| AppError::Internal("Customer lookup failed".into()))?
        .ok_or(AppError::Forbidden)?;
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
