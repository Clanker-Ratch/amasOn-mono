use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, put},
};
use domain::events::DomainEvent;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, MySql, Row, Transaction, mysql::MySqlRow};

use super::{
    explicit_null,
    repo::{self, Manager},
};
use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

type Tx<'a> = Transaction<'a, MySql>;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/roles/{id}",
            get(get_role).patch(edit_role).delete(delete_role),
        )
        .route("/api/v1/roles/{id}/permissions", put(replace_permissions))
        .route("/api/v1/permissions", get(list_permissions))
}

#[derive(Clone, PartialEq, Serialize)]
struct RoleDetails {
    id: i32,
    name: String,
    department_id: Option<i32>,
    description: Option<String>,
}

#[derive(Serialize)]
struct Permission {
    id: i32,
    code: String,
    description: Option<String>,
    department_id: Option<i32>,
}

impl FromRow<'_, MySqlRow> for RoleDetails {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            department_id: row.try_get("department_id")?,
            description: row.try_get("description")?,
        })
    }
}

impl FromRow<'_, MySqlRow> for Permission {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            code: row.try_get("code")?,
            description: row.try_get("description")?,
            department_id: row.try_get("department_id")?,
        })
    }
}

#[derive(Serialize)]
pub(super) struct RoleWithPermissions {
    #[serde(flatten)]
    role: RoleDetails,
    permission_ids: Vec<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewRole {
    name: String,
    department_id: Option<i32>,
    description: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RolePatch {
    name: Option<String>,
    #[serde(default, deserialize_with = "explicit_null")]
    department_id: Option<Option<i32>>,
    #[serde(default, deserialize_with = "explicit_null")]
    description: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PermissionSelection {
    permission_ids: Vec<i32>,
}

async fn administrator(tx: &mut Tx<'_>, caller: EmployeeAccess) -> Result<Manager, AppError> {
    let actor = Manager::lock(tx, caller.user_id).await?;
    if actor.department.is_some() {
        return Err(AppError::Forbidden);
    }
    Ok(actor)
}

async fn lock_role(tx: &mut Tx<'_>, id: i32) -> Result<RoleDetails, AppError> {
    sqlx::query_as(&sql(
        "SELECT id, name, department_id, description FROM {prefix}role WHERE id = ? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(repo::db_error)?
    .ok_or(AppError::NotFound("Role"))
}

async fn permission_ids(tx: &mut Tx<'_>, id: i32) -> Result<Vec<i32>, AppError> {
    sqlx::query_scalar(&sql("SELECT permission_id FROM {prefix}role_permission WHERE role_id = ? ORDER BY permission_id FOR UPDATE"))
        .bind(id).fetch_all(&mut **tx).await.map_err(repo::db_error)
}

async fn role_users(tx: &mut Tx<'_>, id: i32) -> Result<Vec<i32>, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT user_id FROM {prefix}user_role WHERE role_id = ? ORDER BY user_id FOR UPDATE",
    ))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(repo::db_error)
}

async fn validate_role(tx: &mut Tx<'_>, role: &RoleDetails) -> Result<(), AppError> {
    if role.name.is_empty()
        || role.name.chars().count() > 60
        || role.name.chars().any(char::is_control)
        || role
            .description
            .as_ref()
            .is_some_and(|s| s.chars().count() > 255)
        || role.department_id.is_some_and(|id| id <= 0)
    {
        return Err(AppError::InvalidRequest("Invalid role details".into()));
    }
    repo::check_department(tx, role.department_id).await
}

fn role_write_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        return AppError::Conflict {
            code: "ROLE_NAME_TAKEN",
            message: "A role with that name already exists in this department",
        };
    }
    repo::db_error(error)
}

fn role_in_use() -> AppError {
    AppError::Conflict {
        code: "ROLE_IN_USE",
        message: "Remove the role from its users or document grants before deleting it or changing its department",
    }
}

async fn catalogue(tx: &mut Tx<'_>) -> Result<Vec<Permission>, AppError> {
    sqlx::query_as(&sql(
        "SELECT id, code, description, department_id FROM {prefix}permission ORDER BY code",
    ))
    .fetch_all(&mut **tx)
    .await
    .map_err(repo::db_error)
}

async fn list_permissions(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<Permission>>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    administrator(&mut tx, caller).await?;
    let permissions = catalogue(&mut tx).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(permissions))
}

async fn get_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
) -> Result<Json<RoleWithPermissions>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    administrator(&mut tx, caller).await?;
    let role = lock_role(&mut tx, id).await?;
    let permission_ids = permission_ids(&mut tx, id).await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(RoleWithPermissions {
        role,
        permission_ids,
    }))
}

pub(super) async fn create_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<NewRole>, JsonRejection>,
) -> Result<(StatusCode, Json<RoleWithPermissions>), AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = administrator(&mut tx, caller).await?;
    let Json(input) = body.map_err(|_| AppError::InvalidRequest("Invalid role details".into()))?;
    let mut role = RoleDetails {
        id: 0,
        name: input.name.trim().to_owned(),
        department_id: input.department_id,
        description: input.description,
    };
    validate_role(&mut tx, &role).await?;
    let result = sqlx::query(&sql("INSERT INTO {prefix}role (name, department_id, description, created_by) VALUES (?, ?, ?, ?)"))
        .bind(&role.name).bind(role.department_id).bind(&role.description).bind(actor.id).execute(&mut *tx).await.map_err(role_write_error)?;
    role.id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted role ID".into()))?;
    crate::audit::record_auth(
        &state,
        &mut tx,
        actor.id,
        "create",
        "role",
        role.id,
        (None, Some(json!(role))),
    )
    .await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok((
        StatusCode::CREATED,
        Json(RoleWithPermissions {
            role,
            permission_ids: vec![],
        }),
    ))
}

async fn edit_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
    body: Result<Json<RolePatch>, JsonRejection>,
) -> Result<Json<RoleWithPermissions>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = administrator(&mut tx, caller).await?;
    let Json(patch) = body.map_err(|_| AppError::InvalidRequest("Invalid role details".into()))?;
    let before = lock_role(&mut tx, id).await?;
    let role = RoleDetails {
        id,
        name: patch
            .name
            .map_or_else(|| before.name.clone(), |name| name.trim().to_owned()),
        department_id: patch.department_id.unwrap_or(before.department_id),
        description: patch
            .description
            .unwrap_or_else(|| before.description.clone()),
    };
    validate_role(&mut tx, &role).await?;
    let permission_ids = permission_ids(&mut tx, id).await?;
    if role.department_id != before.department_id {
        if !role_users(&mut tx, id).await?.is_empty() {
            return Err(role_in_use());
        }
        validate_selection(&mut tx, role.department_id, &permission_ids).await?;
    }
    if role != before {
        sqlx::query(&sql(
            "UPDATE {prefix}role SET name = ?, department_id = ?, description = ? WHERE id = ?",
        ))
        .bind(&role.name)
        .bind(role.department_id)
        .bind(&role.description)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(role_write_error)?;
        crate::audit::record_auth(
            &state,
            &mut tx,
            actor.id,
            "update",
            "role",
            id,
            (Some(json!(before)), Some(json!(role))),
        )
        .await?;
    }
    tx.commit().await.map_err(repo::db_error)?;
    Ok(Json(RoleWithPermissions {
        role,
        permission_ids,
    }))
}

async fn delete_role(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
) -> Result<StatusCode, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = administrator(&mut tx, caller).await?;
    let role = lock_role(&mut tx, id).await?;
    if !role_users(&mut tx, id).await?.is_empty() {
        return Err(role_in_use());
    }
    let permission_ids = permission_ids(&mut tx, id).await?;
    // The existing foreign key protects a role in use by document overrides.
    sqlx::query(&sql("DELETE FROM {prefix}role WHERE id = ?"))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|error| error.is_foreign_key_violation())
            {
                role_in_use()
            } else {
                repo::db_error(error)
            }
        })?;
    crate::audit::record_auth(
        &state,
        &mut tx,
        actor.id,
        "delete",
        "role",
        id,
        (
            Some(json!(RoleWithPermissions {
                role,
                permission_ids
            })),
            None,
        ),
    )
    .await?;
    tx.commit().await.map_err(repo::db_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn validate_selection(
    tx: &mut Tx<'_>,
    department_id: Option<i32>,
    ids: &[i32],
) -> Result<(), AppError> {
    let permissions = catalogue(tx).await?;
    if ids.iter().any(|id| {
        !permissions.iter().any(|p| {
            p.id == *id
                && (department_id.is_none()
                    || p.department_id.is_none()
                    || department_id == p.department_id)
        })
    }) {
        return Err(AppError::Unprocessable {
            code: "INVALID_ROLE_PERMISSIONS",
            message: "Choose existing permissions compatible with the role's department".into(),
        });
    }
    Ok(())
}

async fn replace_permissions(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Path(id): Path<i32>,
    body: Result<Json<PermissionSelection>, JsonRejection>,
) -> Result<Json<RoleWithPermissions>, AppError> {
    let mut tx = state.database.begin().await.map_err(repo::db_error)?;
    let actor = administrator(&mut tx, caller).await?;
    let Json(input) =
        body.map_err(|_| AppError::InvalidRequest("Invalid permission selection".into()))?;
    let role = lock_role(&mut tx, id).await?;
    let before = permission_ids(&mut tx, id).await?;
    let mut selected = input.permission_ids;
    selected.sort_unstable();
    selected.dedup();
    validate_selection(&mut tx, role.department_id, &selected).await?;
    let mut invalidations = Vec::new();
    if before != selected {
        let users = role_users(&mut tx, id).await?;
        sqlx::query(&sql(
            "DELETE FROM {prefix}role_permission WHERE role_id = ?",
        ))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(repo::db_error)?;
        for permission in &selected {
            sqlx::query(&sql(
                "INSERT INTO {prefix}role_permission (role_id, permission_id) VALUES (?, ?)",
            ))
            .bind(id)
            .bind(permission)
            .execute(&mut *tx)
            .await
            .map_err(repo::db_error)?;
        }
        crate::audit::record_auth(
            &state,
            &mut tx,
            actor.id,
            "update",
            "role",
            id,
            (
                Some(json!({"permission_ids": before})),
                Some(json!({"permission_ids": selected})),
            ),
        )
        .await?;
        for user_id in users {
            invalidations.push(
                state
                    .events
                    .stage(
                        &mut *tx,
                        Some(&actor.email),
                        DomainEvent::PermissionsChanged { user_id },
                    )
                    .await?,
            );
        }
    }
    tx.commit().await.map_err(repo::db_error)?;
    for event in invalidations {
        state.events.dispatch(event);
    }
    Ok(Json(RoleWithPermissions {
        role,
        permission_ids: selected,
    }))
}
