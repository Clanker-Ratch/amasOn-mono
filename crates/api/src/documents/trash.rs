//! The trash and the files shared on their own (#427). Deleting a folder or a
//! file only moves it to the trash; it can be restored for `TRASH_DAYS` days
//! by whoever trashed it or the owner of its private drive, and after that it
//! is gone for good.

use axum::{
    Json, Router,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Serialize;
use serde_json::json;

use super::{
    DOCUMENT_COLUMNS, Document, DocumentRow, Tx, access, access::TRASH_DAYS, database_error,
    document,
};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/trash", get(list_trash))
        .route("/api/v1/trash/folders/{id}/restore", post(restore_folder))
        .route(
            "/api/v1/trash/documents/{id}/restore",
            post(restore_document),
        )
        .route("/api/v1/documents/shared", get(shared_documents))
}

#[derive(Serialize)]
struct TrashedFolder {
    id: i32,
    name: String,
    #[serde(with = "domain::time::madrid")]
    trashed_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct TrashedDocument {
    #[serde(flatten)]
    document: Document,
    #[serde(with = "domain::time::madrid")]
    trashed_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct Trash {
    folders: Vec<TrashedFolder>,
    documents: Vec<TrashedDocument>,
}

/// Whether the caller may restore what they see in the trash: they trashed
/// it, or it is in their private drive.
const MINE: &str = "(t.trashed_by = ? OR df.drive_owner_id = ?)";

async fn list_trash(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Trash>, AppError> {
    let user = caller.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    purge(&mut tx).await?;
    let folders: Vec<(i32, String, String)> = sqlx::query_as(&sql(&format!(
        "SELECT t.id, t.name, DATE_FORMAT(t.trashed_at, '%Y-%m-%d %H:%i:%s')
         FROM {{prefix}}folder t JOIN {{prefix}}folder df ON df.id = t.id
         WHERE t.trashed_at >= UTC_TIMESTAMP() - INTERVAL {TRASH_DAYS} DAY AND {MINE}
         ORDER BY t.trashed_at DESC, t.id"
    )))
    .bind(user)
    .bind(user)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let documents: Vec<(i32, String)> = sqlx::query_as(&sql(&format!(
        "SELECT t.id, DATE_FORMAT(t.trashed_at, '%Y-%m-%d %H:%i:%s')
         FROM {{prefix}}document t JOIN {{prefix}}folder df ON df.id = t.folder_id
         WHERE t.active = 1 AND t.trashed_at >= UTC_TIMESTAMP() - INTERVAL {TRASH_DAYS} DAY AND {MINE}
         ORDER BY t.trashed_at DESC, t.id"
    )))
    .bind(user)
    .bind(user)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let mut trashed_documents = Vec::with_capacity(documents.len());
    for (id, trashed_at) in documents {
        let row: DocumentRow = sqlx::query_as(&sql(&format!(
            "SELECT {DOCUMENT_COLUMNS} FROM {{prefix}}document d WHERE d.id = ?"
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        trashed_documents.push(TrashedDocument {
            document: document(row)?.0,
            trashed_at: timestamp(&trashed_at)?,
        });
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Trash {
        folders: folders
            .into_iter()
            .map(|(id, name, trashed_at)| {
                Ok(TrashedFolder {
                    id,
                    name,
                    trashed_at: timestamp(&trashed_at)?,
                })
            })
            .collect::<Result<_, AppError>>()?,
        documents: trashed_documents,
    }))
}

async fn restore_folder(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    restore(state, caller, path, "folder", "id").await
}

async fn restore_document(
    state: State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    restore(state, caller, path, "document", "folder_id").await
}

async fn restore(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
    table: &str,
    folder_column: &str,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let user = caller.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let active = if table == "document" {
        "AND t.active = 1"
    } else {
        ""
    };
    let found: bool = sqlx::query_scalar(&sql(&format!(
        "SELECT EXISTS(SELECT 1 FROM {{prefix}}{table} t JOIN {{prefix}}folder df ON df.id = t.{folder_column}
         WHERE t.id = ? {active} AND t.trashed_at >= UTC_TIMESTAMP() - INTERVAL {TRASH_DAYS} DAY AND {MINE}
         FOR UPDATE)"
    )))
    .bind(id)
    .bind(user)
    .bind(user)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if !found {
        return Err(AppError::NotFound(if table == "document" {
            "Document"
        } else {
            "Folder"
        }));
    }
    sqlx::query(&sql(&format!(
        "UPDATE {{prefix}}{table} SET trashed_at = NULL, trashed_by = NULL WHERE id = ?"
    )))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        user,
        "update",
        table,
        id,
        Some(json!({"trashed":true})),
        Some(json!({"trashed":false})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Files shared with the caller on their own, whose folder they cannot open:
/// Google Drive's "Shared with me" for single files.
async fn shared_documents(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<Document>>, AppError> {
    let user = caller.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let access = access::load(&mut tx, user).await?;
    let rows: Vec<DocumentRow> = sqlx::query_as(&sql(&format!(
        "SELECT {DOCUMENT_COLUMNS} FROM {{prefix}}document d
         JOIN {{prefix}}app_user u ON u.id = ?
         WHERE d.active = 1 AND d.trashed_at IS NULL AND ({SHARED_DIRECTLY})
         ORDER BY d.name, d.id"
    )))
    .bind(user)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    let mut documents = Vec::new();
    for row in rows {
        let (document, _) = document(row)?;
        let folder = document.folder_id;
        if access.level(folder).is_none() && !hidden(&access, folder) {
            documents.push(document);
        }
    }
    Ok(Json(documents))
}

/// Whether the document `d` names the user `u` in its own list.
pub(super) const SHARED_DIRECTLY: &str = "EXISTS(SELECT 1 FROM {prefix}document_grant g
      WHERE g.document_id = d.id AND (g.scope = 'company' OR (g.scope = 'user' AND g.user_id = u.id)
        OR (g.scope = 'department' AND g.department_id <=> u.department_id)))
    OR EXISTS(SELECT 1 FROM {prefix}document_permission dp
      JOIN {prefix}user_role ur ON ur.role_id = dp.role_id AND ur.user_id = u.id
      JOIN {prefix}role r ON r.id = dp.role_id WHERE dp.document_id = d.id
        AND (r.department_id IS NULL OR r.department_id <=> u.department_id))";

pub(super) async fn shared_directly(tx: &mut Tx<'_>, user: i32, id: i32) -> Result<bool, AppError> {
    let shared: bool = sqlx::query_scalar(&sql(&format!(
        "SELECT EXISTS(SELECT 1 FROM {{prefix}}document d JOIN {{prefix}}app_user u ON u.id = ?
         WHERE d.id = ? AND ({SHARED_DIRECTLY}))"
    )))
    .bind(user)
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    if !shared {
        return Ok(false);
    }
    // Not when its folder, or one above it, is in the trash.
    let folder: i32 =
        sqlx::query_scalar(&sql("SELECT folder_id FROM {prefix}document WHERE id = ?"))
            .bind(id)
            .fetch_one(&mut **tx)
            .await
            .map_err(database_error)?;
    let access = access::load(tx, user).await?;
    Ok(!hidden(&access, folder))
}

pub(super) fn hidden(access: &access::Access, mut folder: i32) -> bool {
    for _ in 0..=access.folders.len() {
        let Some(info) = access.folders.get(&folder) else {
            return false;
        };
        if info.trashed {
            return true;
        }
        match info.parent {
            Some(parent) => folder = parent,
            None => return false,
        }
    }
    false
}

/// Empties the trash: files trashed more than `TRASH_DAYS` days ago, alone or
/// with a folder, are deactivated for good, as deleting did before.
async fn purge(tx: &mut Tx<'_>) -> Result<(), AppError> {
    sqlx::query(&sql(&format!(
        "UPDATE {{prefix}}document SET active = 0
         WHERE active = 1 AND trashed_at < UTC_TIMESTAMP() - INTERVAL {TRASH_DAYS} DAY"
    )))
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    let expired: Vec<(i32, Option<i32>, bool)> = sqlx::query_as(&sql(&format!(
        "SELECT id, parent_folder_id,
           trashed_at IS NOT NULL AND trashed_at < UTC_TIMESTAMP() - INTERVAL {TRASH_DAYS} DAY
         FROM {{prefix}}folder"
    )))
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let parents: std::collections::HashMap<i32, (Option<i32>, bool)> = expired
        .into_iter()
        .map(|(id, parent, gone)| (id, (parent, gone)))
        .collect();
    let gone: Vec<i32> = parents
        .keys()
        .copied()
        .filter(|&id| {
            let mut current = Some(id);
            for _ in 0..=parents.len() {
                let Some((parent, gone)) = current.and_then(|id| parents.get(&id)) else {
                    return false;
                };
                if *gone {
                    return true;
                }
                current = *parent;
            }
            false
        })
        .collect();
    for folder in gone {
        sqlx::query(&sql(
            "UPDATE {prefix}document SET active = 0 WHERE active = 1 AND folder_id = ?",
        ))
        .bind(folder)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

fn timestamp(value: &str) -> Result<DateTime<Utc>, AppError> {
    Ok(NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .map_err(|_| AppError::Internal("Invalid trash timestamp in the database".into()))?
        .and_utc())
}
