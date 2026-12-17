use std::marker::PhantomData;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::access_user_id;
use crate::{AppState, credentials::active_employee, error::AppError, tables::sql};

/// A currently active employee or administrator identified by an access JWT.
pub struct EmployeeAccess {
    pub user_id: i32,
}

impl FromRequestParts<AppState> for EmployeeAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let user_id = access_user_id(&parts.headers, state)?;

        if !active_employee(&state.database, user_id)
            .await
            .map_err(|_| AppError::Internal("Employee lookup for permission check failed".into()))?
        {
            return Err(AppError::Unauthenticated);
        }

        Ok(Self { user_id })
    }
}

/// Database permission code declared by a route's handler.
pub trait RoutePermission {
    const CODE: &'static str;
}

/// Requires an explicit role grant valid for the caller's department, or an
/// administrator.
pub struct RequirePermission<P: RoutePermission> {
    pub employee: EmployeeAccess,
    permission: PhantomData<P>,
}

impl<P: RoutePermission> FromRequestParts<AppState> for RequirePermission<P> {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let employee = EmployeeAccess::from_request_parts(parts, state).await?;
        if !employee.allows(&state.database, P::CODE).await? {
            return Err(AppError::Forbidden);
        }

        Ok(Self {
            employee,
            permission: PhantomData,
        })
    }
}

impl EmployeeAccess {
    pub(crate) async fn allows(
        &self,
        database: &sqlx::MySqlPool,
        code: &str,
    ) -> Result<bool, AppError> {
        // An active administrator passes every permission check (PO decision,
        // 2026-12-16); everyone else needs a role grant.
        let administrator: bool =
            sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}app_user
                WHERE id = ? AND active = 1 AND type = 'admin')"))
            .bind(self.user_id)
            .fetch_one(database)
            .await
            .map_err(|_| AppError::Internal("Role permission lookup failed".into()))?;
        Ok(administrator || self.granted(database, code).await?)
    }

    /// Whether a role grants the permission. Unlike [`Self::allows`], the
    /// administrator gets no pass: it is for what sits above them, such as
    /// the superadmin log.
    pub(crate) async fn granted(
        &self,
        database: &sqlx::MySqlPool,
        code: &str,
    ) -> Result<bool, AppError> {
        sqlx::query_scalar(&sql("SELECT EXISTS(
                SELECT 1 FROM {prefix}app_user AS employee
                JOIN {prefix}user_role AS ur ON ur.user_id = employee.id
                JOIN {prefix}role AS r ON r.id = ur.role_id
                JOIN {prefix}role_permission AS rp ON rp.role_id = r.id
                JOIN {prefix}permission AS p ON p.id = rp.permission_id
                WHERE employee.id = ? AND employee.active = 1
                    AND employee.type IN ('employee', 'admin')
                    AND p.code = ?
                    AND (r.department_id IS NULL OR r.department_id = employee.department_id)
                    AND (p.department_id IS NULL OR p.department_id = employee.department_id)
            )"))
        .bind(self.user_id)
        .bind(code)
        .fetch_one(database)
        .await
        .map_err(|_| AppError::Internal("Role permission lookup failed".into()))
    }
}
