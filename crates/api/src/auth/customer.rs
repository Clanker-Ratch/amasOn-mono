use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::access_user_id;
use crate::{AppState, error::AppError, tables::sql};

/// An active customer account identified by an access JWT. A customer
/// account is the `app_user` of type `customer` that its `customer` row
/// points to through `user_id`.
pub struct CustomerAccess {
    pub user_id: i32,
    pub customer_id: i32,
}

impl FromRequestParts<AppState> for CustomerAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let user_id = access_user_id(&parts.headers, state)?;
        let customer_id: Option<i32> = sqlx::query_scalar(&sql(
            "SELECT c.id FROM {prefix}customer c JOIN {prefix}app_user u ON u.id = c.user_id
             WHERE u.id = ? AND u.active = 1 AND u.type = 'customer' AND c.active = 1",
        ))
        .bind(user_id)
        .fetch_optional(&state.database)
        .await
        .map_err(|_| AppError::Internal("Customer lookup failed".into()))?;
        customer_id
            .map(|customer_id| Self {
                user_id,
                customer_id,
            })
            .ok_or(AppError::Unauthenticated)
    }
}
