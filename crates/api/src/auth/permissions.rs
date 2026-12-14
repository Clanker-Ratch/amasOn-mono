use std::marker::PhantomData;

use axum::extract::FromRequestParts;
use axum::http::{header, request::Parts};

use crate::{AppState, credentials::active_employee, error::AppError, jwt::Purpose};

/// A currently active employee or administrator identified by an access JWT.
pub struct EmployeeAccess {
    pub user_id: i32,
}

impl FromRequestParts<AppState> for EmployeeAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let session = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .and_then(|(_, token)| state.jwt.verify(token))
            .filter(|session| session.purpose == Purpose::Access)
            .ok_or(AppError::Unauthenticated)?;

        if !active_employee(&state.database, session.user_id)
            .await
            .map_err(|_| AppError::Internal("Employee lookup for permission check failed".into()))?
        {
            return Err(AppError::Unauthenticated);
        }

        Ok(Self {
            user_id: session.user_id,
        })
    }
}

/// Database permission code declared by a route's handler.
pub trait RoutePermission {
    const CODE: &'static str;
}

/// Requires an explicit role grant valid for the caller's department.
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
        sqlx::query_scalar(
            "SELECT EXISTS(
                SELECT 1 FROM DEV_app_user AS employee
                JOIN DEV_user_role AS ur ON ur.user_id = employee.id
                JOIN DEV_role AS r ON r.id = ur.role_id
                JOIN DEV_role_permission AS rp ON rp.role_id = r.id
                JOIN DEV_permission AS p ON p.id = rp.permission_id
                WHERE employee.id = ? AND employee.active = 1
                    AND employee.type IN ('employee', 'admin')
                    AND p.code = ?
                    AND (r.department_id IS NULL OR r.department_id = employee.department_id)
                    AND (p.department_id IS NULL OR p.department_id = employee.department_id)
            )",
        )
        .bind(self.user_id)
        .bind(code)
        .fetch_one(database)
        .await
        .map_err(|_| AppError::Internal("Role permission lookup failed".into()))
    }
}
