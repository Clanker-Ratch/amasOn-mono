//! Permissions of a single document (DOC-07). A document with its own list
//! uses it instead of the grants of its folder, but its folder must still be
//! visible to the employee, or shared directly. The selected level also governs changes.

use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    Document, Grant, Tx, access, check_role, database_error, invalid, load_document, lock_folder,
    require_role_grant_manager,
};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

/// Whether the user bound to the `?` may view the document `d`, once its
/// folder is known to be visible to them. As with folders, a role scoped to a
/// department only counts for an employee of that department. A document
/// with rows in `document_permission` or `document_grant` (#406) uses only
/// those. The owner of a private drive, and the administrator in a shared
/// drive, see every document of it.
pub(super) const DOCUMENT_VISIBLE: &str = "EXISTS(
    SELECT 1 FROM {prefix}app_user u WHERE u.id = ? AND (EXISTS(SELECT 1 FROM {prefix}folder df
        WHERE df.id = d.folder_id AND (df.drive_owner_id = u.id
          OR (u.type = 'admin' AND df.drive_owner_id IS NULL)))
      OR (NOT EXISTS(SELECT 1 FROM {prefix}document_permission dp WHERE dp.document_id = d.id)
        AND NOT EXISTS(SELECT 1 FROM {prefix}document_grant g WHERE g.document_id = d.id))
      OR EXISTS(SELECT 1 FROM {prefix}document_permission dp
        JOIN {prefix}user_role ur ON ur.role_id = dp.role_id AND ur.user_id = u.id
        JOIN {prefix}role r ON r.id = dp.role_id WHERE dp.document_id = d.id
          AND (r.department_id IS NULL OR r.department_id = u.department_id))
      OR EXISTS(SELECT 1 FROM {prefix}document_grant g WHERE g.document_id = d.id
        AND (g.scope = 'company' OR (g.scope = 'user' AND g.user_id = u.id)
          OR (g.scope = 'department' AND g.department_id = u.department_id)))))";

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/documents/{id}/permissions",
        get(list_permissions).put(replace_permissions),
    )
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RoleGrant {
    role_id: i32,
    access_level: Grant,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentPermissions {
    permissions: Vec<RoleGrant>,
}

/// The document's own permissions. Empty when it uses those of its folder.
async fn list_permissions(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Vec<RoleGrant>>, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_managed(&mut tx, caller.user_id, id).await?;
    let grants = load(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(role_grants(&grants)))
}

/// Replaces the whole list at once: changing one role at a time would leave
/// the others without access after the first change. An empty list returns the
/// document to the permissions of its folder.
async fn replace_permissions(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<DocumentPermissions>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let Json(input) = body.map_err(|_| invalid("Invalid permission request"))?;
    let mut after = BTreeMap::new();
    for grant in input.permissions {
        if after.insert(grant.role_id, grant.access_level).is_some() {
            return Err(invalid("A role can appear only once"));
        }
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let department = lock_managed(&mut tx, caller.user_id, id).await?;
    for role in after.keys() {
        check_role(&mut tx, *role, department).await?;
    }
    let before = load(&mut tx, id).await?;
    if before != after {
        sqlx::query(&sql(
            "DELETE FROM {prefix}document_permission WHERE document_id=?",
        ))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        for (role, grant) in &after {
            sqlx::query(&sql(
                "INSERT INTO {prefix}document_permission (document_id,role_id,access_level) VALUES (?,?,?)",
            ))
            .bind(id)
            .bind(role)
            .bind(grant.value())
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        let action = match (before.is_empty(), after.is_empty()) {
            (true, _) => "create",
            (_, true) => "delete",
            _ => "update",
        };
        let recorded = |grants: &BTreeMap<i32, Grant>| {
            (!grants.is_empty()).then(|| json!(role_grants(grants)))
        };
        audit::record(
            &mut tx,
            caller.user_id,
            action,
            "document_permission",
            id,
            recorded(&before),
            recorded(&after),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Locks the document and its folder, and returns the folder's department.
/// Only those who may set the permissions of the folder pass.
async fn lock_managed(tx: &mut Tx<'_>, user: i32, id: i32) -> Result<Option<i32>, AppError> {
    let (document, _) = load_document(tx, id).await?;
    let department = lock_folder(tx, document.folder_id).await?;
    require_role_grant_manager(tx, user, document.folder_id, department).await?;
    Ok(department)
}

async fn load(tx: &mut Tx<'_>, id: i32) -> Result<BTreeMap<i32, Grant>, AppError> {
    let rows: Vec<(i32, String)> = sqlx::query_as(&sql(
        "SELECT role_id, CAST(access_level AS CHAR) FROM {prefix}document_permission WHERE document_id=?",
    ))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    rows.into_iter()
        .map(|(role, level)| {
            Grant::parse(&level)
                .map(|grant| (role, grant))
                .ok_or_else(|| AppError::Internal("Invalid document grant".into()))
        })
        .collect()
}

fn role_grants(grants: &BTreeMap<i32, Grant>) -> Vec<RoleGrant> {
    grants
        .iter()
        .map(|(&role_id, &access_level)| RoleGrant {
            role_id,
            access_level,
        })
        .collect()
}

pub(super) async fn require_visible(tx: &mut Tx<'_>, user: i32, id: i32) -> Result<(), AppError> {
    let query = sql(&format!(
        "SELECT EXISTS(SELECT 1 FROM {{prefix}}document d WHERE d.id = ? AND {DOCUMENT_VISIBLE})"
    ));
    let visible: bool = sqlx::query_scalar(&query)
        .bind(id)
        .bind(user)
        .fetch_one(&mut **tx)
        .await
        .map_err(database_error)?;
    if visible {
        Ok(())
    } else {
        Err(AppError::NotFound("Document"))
    }
}

/// The effective access to a single file. Its explicit grants replace inherited
/// grants, except that a private drive owner or the administrator of a shared
/// drive keeps control. A file shared directly needs no access to its folder.
pub(super) async fn require_change(
    tx: &mut Tx<'_>,
    user: i32,
    document: &Document,
) -> Result<(), AppError> {
    let folder = document.folder_id;
    let access = access::load(tx, user).await?;
    if super::trash::hidden(&access, folder) {
        return Err(AppError::NotFound("Document"));
    }
    let drive_owner = access
        .folders
        .get(&access.root(folder))
        .and_then(|root| root.drive_owner);
    if domain::documents::controls_drive(user, access.admin, drive_owner) {
        return Ok(());
    }
    let (custom, rank): (bool, i32) = sqlx::query_as(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}document_permission WHERE document_id=d.id)
              OR EXISTS(SELECT 1 FROM {prefix}document_grant WHERE document_id=d.id),
              GREATEST(COALESCE((SELECT MAX(CASE dp.access_level WHEN 'owner' THEN 3 WHEN 'edit' THEN 2 ELSE 1 END)
                FROM {prefix}document_permission dp JOIN {prefix}user_role ur ON ur.role_id=dp.role_id AND ur.user_id=u.id
                JOIN {prefix}role r ON r.id=dp.role_id WHERE dp.document_id=d.id
                  AND (r.department_id IS NULL OR r.department_id <=> u.department_id)),0),
                COALESCE((SELECT MAX(CASE g.access_level WHEN 'owner' THEN 3 WHEN 'edit' THEN 2 ELSE 1 END)
                FROM {prefix}document_grant g WHERE g.document_id=d.id AND
                 (g.scope='company' OR (g.scope='user' AND g.user_id=u.id)
                    OR (g.scope='department' AND g.department_id <=> u.department_id))),0))
         FROM {prefix}document d JOIN {prefix}app_user u ON u.id=? WHERE d.id=?",
    )).bind(user).bind(document.id).fetch_one(&mut **tx).await.map_err(database_error)?;
    let level =
        domain::documents::document_level(access.level(folder), Grant::from_rank(rank), custom)
            .ok_or(AppError::NotFound("Document"))?;
    if level.can_change(user, document.owner_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}
