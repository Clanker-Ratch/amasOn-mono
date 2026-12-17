use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::access_session;
use crate::{AppState, credentials::active_collaborator, error::AppError, jwt::AccountKind};

/// An active collaborator account (`app_user` of type `collaborator`)
/// identified by an access JWT. It has no roles: what it may open comes from
/// `credentials::account_services`.
pub struct CollaboratorAccess {
    pub user_id: i32,
}

impl FromRequestParts<AppState> for CollaboratorAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = access_session(&parts.headers, state)?;
        if session.account != AccountKind::Collaborator {
            return Err(AppError::Forbidden);
        }
        if !active_collaborator(&state.database, session.user_id)
            .await
            .map_err(|_| AppError::Internal("Collaborator lookup failed".into()))?
        {
            return Err(AppError::Unauthenticated);
        }
        Ok(Self {
            user_id: session.user_id,
        })
    }
}
