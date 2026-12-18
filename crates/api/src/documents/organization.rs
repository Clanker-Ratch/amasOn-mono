use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    routing::{delete, patch},
};
use serde::Deserialize;
use serde_json::json;

use super::{Tx, database_error, invalid, load_document, lock_folder, require_folder};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/folders/{id}", delete(delete_folder))
        .route("/api/v1/folders/{id}/move", patch(move_folder))
        .route("/api/v1/documents/{id}/move", patch(move_document))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Destination {
    folder_id: i32,
}

/// Moves the folder, with everything inside, to the trash (#427). Anyone who
/// can edit it may; a private drive itself cannot be trashed.
async fn delete_folder(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let user = caller.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_folder(&mut tx, id).await?;
    require_folder(&mut tx, user, id, true).await?;
    let drive_root: bool = sqlx::query_scalar(&sql(
        "SELECT parent_folder_id IS NULL AND drive_owner_id IS NOT NULL FROM {prefix}folder WHERE id=?",
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if drive_root {
        return Err(AppError::Forbidden);
    }
    sqlx::query(&sql(
        "UPDATE {prefix}folder SET trashed_at=UTC_TIMESTAMP(), trashed_by=? WHERE id=?",
    ))
    .bind(user)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        user,
        "delete",
        "folder",
        id,
        Some(json!({"id":id})),
        Some(json!({"trashed":true})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn move_document(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Destination>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let target = destination(body)?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (document, _) = load_document(&mut tx, id).await?;
    let source = document.folder_id;
    lock_folder(&mut tx, source).await?;
    require_folder(&mut tx, caller.user_id, source, true).await?;
    lock_folder(&mut tx, target).await?;
    require_folder(&mut tx, caller.user_id, target, true).await?;
    if source != target {
        sqlx::query(&sql(
            "UPDATE {prefix}document SET folder_id=?, updated_at=UTC_TIMESTAMP() WHERE id=?",
        ))
        .bind(target)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        audit::record(
            &mut tx,
            caller.user_id,
            "update",
            "document",
            id,
            Some(json!({"folder_id":source})),
            Some(json!({"folder_id":target})),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn move_folder(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Destination>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let target = destination(body)?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (parent, department) = folder_position(&mut tx, id).await?;
    require_folder(&mut tx, caller.user_id, id, true).await?;
    let target_department = lock_folder(&mut tx, target).await?;
    require_folder(&mut tx, caller.user_id, target, true).await?;
    if department != target_department {
        return Err(invalid("Folders must stay within their department"));
    }
    let drives: (Option<i32>, Option<i32>) = sqlx::query_as(&sql(
        "SELECT (SELECT drive_owner_id FROM {prefix}folder WHERE id=?),
                (SELECT drive_owner_id FROM {prefix}folder WHERE id=?)",
    ))
    .bind(id)
    .bind(target)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if drives.0 != drives.1 {
        return Err(invalid("Folders must stay within their drive"));
    }
    // Lock the ancestry while checking it so competing moves cannot create a cycle.
    let mut ancestor = Some(target);
    let mut visited = HashSet::new();
    while let Some(current) = ancestor {
        if current == id || !visited.insert(current) {
            return Err(invalid(
                "A folder cannot be moved into itself or a descendant",
            ));
        }
        ancestor = folder_position(&mut tx, current).await?.0;
    }
    if parent != Some(target) {
        sqlx::query(&sql(
            "UPDATE {prefix}folder SET parent_folder_id=? WHERE id=?",
        ))
        .bind(target)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation())
            {
                AppError::Conflict {
                    code: "FOLDER_NAME_CONFLICT",
                    message: "The destination already has a folder with that name",
                }
            } else {
                database_error(error)
            }
        })?;
        audit::record(
            &mut tx,
            caller.user_id,
            "update",
            "folder",
            id,
            Some(json!({"parent_id":parent})),
            Some(json!({"parent_id":target})),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn destination(body: Result<Json<Destination>, JsonRejection>) -> Result<i32, AppError> {
    let Json(body) = body.map_err(|_| invalid("Invalid move destination"))?;
    if body.folder_id <= 0 {
        return Err(invalid("Invalid move destination"));
    }
    Ok(body.folder_id)
}

async fn folder_position(tx: &mut Tx<'_>, id: i32) -> Result<(Option<i32>, Option<i32>), AppError> {
    sqlx::query_as(&sql(
        "SELECT parent_folder_id, department_id FROM {prefix}folder WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Folder"))
}
