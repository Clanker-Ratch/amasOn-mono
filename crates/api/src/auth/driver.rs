use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::{CollaboratorAccess, CustomerAccess, EmployeeAccess, access_session};
use crate::{AppState, credentials::approved_driver, error::AppError, jwt::AccountKind};

/// Permission of the driver app: today's route, its stops and the returns.
pub const DRIVE_ROUTES: &str = "routes.drive";

/// A driver identified by an access JWT: an employee with `routes.drive`, or a
/// collaborator or customer with an approved driver application (an outside
/// driver).
/// Anyone else gets 403.
pub struct DriverAccess {
    pub user_id: i32,
}

impl FromRequestParts<AppState> for DriverAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        match access_session(&parts.headers, state)?.account {
            AccountKind::Employee => {
                let employee = EmployeeAccess::from_request_parts(parts, state).await?;
                if !employee.allows(&state.database, DRIVE_ROUTES).await? {
                    return Err(AppError::Forbidden);
                }
                Ok(Self {
                    user_id: employee.user_id,
                })
            }
            AccountKind::Collaborator => {
                let collaborator = CollaboratorAccess::from_request_parts(parts, state).await?;
                if !approved_driver(&state.database, collaborator.user_id)
                    .await
                    .map_err(|_| AppError::Internal("Driver lookup failed".into()))?
                {
                    return Err(AppError::Forbidden);
                }
                Ok(Self {
                    user_id: collaborator.user_id,
                })
            }
            AccountKind::Customer => {
                // Applying as a driver does not change the account type, so
                // an approved customer drives with its own session.
                let customer = CustomerAccess::from_request_parts(parts, state).await?;
                if !approved_driver(&state.database, customer.user_id)
                    .await
                    .map_err(|_| AppError::Internal("Driver lookup failed".into()))?
                {
                    return Err(AppError::Forbidden);
                }
                Ok(Self {
                    user_id: customer.user_id,
                })
            }
        }
    }
}
