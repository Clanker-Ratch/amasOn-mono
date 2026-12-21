use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{
        DefaultBodyLimit, Multipart, Path, State,
        multipart::MultipartRejection,
        rejection::{JsonRejection, PathRejection},
    },
    http::{StatusCode, header},
    response::Response,
    routing::{get, post, put},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use domain::{documents::AccessLevel as Grant, events::DomainEvent};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{MySql, Transaction};
use uuid::Uuid;

mod access;
pub(crate) mod billing;
pub mod ftp;
mod grants;
mod organization;
mod permissions;
mod tickets;
mod trash;
pub(crate) use access::hand_over_drive;
use files_service::{DocumentStorage, MAX_FILE_BYTES};
use permissions::DOCUMENT_VISIBLE;

use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

type Tx<'a> = Transaction<'a, MySql>;
type DocumentRow = (i32, i32, String, String, i64, i32, String, String, String);

const DOCUMENT_COLUMNS: &str = "d.id, d.folder_id, d.name, d.mime_type, d.size_bytes,
    d.owner_id, (SELECT u.email FROM {prefix}app_user u WHERE u.id = d.owner_id),
    DATE_FORMAT(d.created_at, '%Y-%m-%d %H:%i:%s'), d.file_path";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/folders", get(list_folders).post(create_folder))
        .route("/api/v1/folders/{id}/documents", get(list_documents))
        .route(
            "/api/v1/folders/{id}/permissions/{role_id}",
            put(set_permission),
        )
        .route(
            "/api/v1/documents",
            post(upload).layer(DefaultBodyLimit::max(MAX_FILE_BYTES + 65536)),
        )
        .route(
            "/api/v1/documents/{id}",
            axum::routing::delete(delete_document).patch(organization::rename_document),
        )
        .route("/api/v1/documents/{id}/download", get(download))
        .merge(organization::routes())
        .merge(permissions::routes())
        .merge(grants::routes())
        .merge(trash::routes())
        .merge(billing::routes())
        .merge(tickets::routes())
}

#[derive(Serialize)]
struct Folder {
    id: i32,
    parent_id: Option<i32>,
    name: String,
    can_edit: bool,
    /// `mine` (the caller's private drive), `shared` (a shared drive) or
    /// `other` (someone else's private drive, shared with the caller).
    drive: &'static str,
    /// The owner of a private drive that is not the caller's.
    owner: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewFolder {
    parent_id: Option<i32>,
    name: String,
    department_id: Option<i32>,
    customer_id: Option<i32>,
    /// Gets edit access to the new folder. Optional: the folder already
    /// inherits the grants of its parent.
    editor_role_id: Option<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderPermission {
    access_level: Grant,
}

#[derive(Serialize)]
pub(crate) struct Document {
    pub(crate) id: i32,
    folder_id: i32,
    pub(crate) name: String,
    mime_type: String,
    size: i64,
    #[serde(skip)]
    owner_id: i32,
    owner: String,
    #[serde(with = "domain::time::madrid")]
    created_at: DateTime<Utc>,
}

fn document(row: DocumentRow) -> Result<(Document, String), AppError> {
    let (id, folder_id, name, mime_type, size, owner_id, owner, created_at, key) = row;
    let created_at = NaiveDateTime::parse_from_str(&created_at, "%Y-%m-%d %H:%M:%S")
        .map_err(|_| AppError::Internal("Invalid document timestamp in the database".into()))?
        .and_utc();
    Ok((
        Document {
            id,
            folder_id,
            name,
            mime_type,
            size,
            owner_id,
            owner,
            created_at,
        },
        key,
    ))
}

async fn list_folders(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<Folder>>, AppError> {
    let mut tx = state.database.begin().await.map_err(database_error)?;
    access::ensure_drive(&mut tx, caller.user_id).await?;
    let access = access::load(&mut tx, caller.user_id).await?;
    let owners: Vec<(i32, String)> = sqlx::query_as(&sql(
        "SELECT id, CONCAT_WS(' ', name, last_name) FROM {prefix}app_user",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    let owners: std::collections::HashMap<i32, String> = owners.into_iter().collect();
    let mut folders: Vec<Folder> = access
        .folders
        .iter()
        .filter(|(id, _)| access.level(**id).is_some())
        .map(|(&id, info)| folder_view(&access, id, info, &owners))
        .collect();
    folders.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(Json(folders))
}

fn folder_view(
    access: &access::Access,
    id: i32,
    info: &access::FolderInfo,
    owners: &std::collections::HashMap<i32, String>,
) -> Folder {
    let drive_owner = access
        .folders
        .get(&access.root(id))
        .and_then(|root| root.drive_owner)
        .or(info.drive_owner);
    let (drive, owner) = match drive_owner {
        Some(owner) if owner == access.user => ("mine", None),
        Some(owner) => ("other", owners.get(&owner).cloned()),
        None => ("shared", None),
    };
    Folder {
        id,
        parent_id: info.parent,
        name: info.name.clone(),
        can_edit: access.level(id).is_some_and(Grant::can_write),
        drive,
        owner,
    }
}

async fn create_folder(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<NewFolder>, JsonRejection>,
) -> Result<(StatusCode, Json<Folder>), AppError> {
    let Json(input) = body.map_err(|_| invalid("Invalid folder request"))?;
    let name = input.name.trim();
    if name.is_empty()
        || name.chars().count() > 150
        || name.chars().any(char::is_control)
        || input.editor_role_id.is_some_and(|role| role <= 0)
    {
        return Err(invalid("Invalid folder details"));
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let admin = is_admin(&mut tx, caller.user_id).await?;
    let (department, drive_owner) = if let Some(parent_id) = input.parent_id {
        let department = lock_folder(&mut tx, parent_id).await?;
        if input.department_id.is_some() && department != input.department_id {
            return Err(invalid("Subfolders must use their parent's department"));
        }
        // Anyone who can edit a folder creates folders in it (#427).
        require_folder(&mut tx, caller.user_id, parent_id, true).await?;
        let drive_owner: Option<i32> = sqlx::query_scalar(&sql(
            "SELECT drive_owner_id FROM {prefix}folder WHERE id = ?",
        ))
        .bind(parent_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        (department, drive_owner)
    } else {
        // Top-level folders are shared drives, created by the administrator.
        if !admin {
            return Err(AppError::Forbidden);
        }
        (input.department_id, None)
    };
    if let Some(role) = input.editor_role_id {
        check_role(&mut tx, role, department).await?;
    }

    let result = sqlx::query(&sql("INSERT INTO {prefix}folder (name,parent_folder_id,department_id,customer_id,owner_id,drive_owner_id,created_at)
                              VALUES (?,?,?,?,?,?,UTC_TIMESTAMP())"))
        .bind(name).bind(input.parent_id).bind(department).bind(input.customer_id).bind(caller.user_id).bind(drive_owner)
        .execute(&mut *tx).await.map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    if let Some(role) = input.editor_role_id {
        save_permission(&mut tx, caller.user_id, id, role, Grant::Edit).await?;
    }
    audit::record(&mut tx, caller.user_id, "create", "folder", id, None,
        Some(json!({"name":name,"parent_id":input.parent_id,"customer_id":input.customer_id,"department_id":department}))).await?;
    let access = access::load(&mut tx, caller.user_id).await?;
    tx.commit().await.map_err(database_error)?;
    let info = access
        .folders
        .get(&id)
        .ok_or(AppError::Internal("Created folder not found".into()))?;
    Ok((
        StatusCode::CREATED,
        Json(folder_view(&access, id, info, &Default::default())),
    ))
}

async fn set_permission(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<(i32, i32)>, PathRejection>,
    body: Result<Json<FolderPermission>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Path((id, role_id)) = path?;
    let Json(input) = body.map_err(|_| invalid("Invalid permission request"))?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let department = lock_folder(&mut tx, id).await?;
    require_role_grant_manager(&mut tx, caller.user_id, id, department).await?;
    check_role(&mut tx, role_id, department).await?;
    save_permission(&mut tx, caller.user_id, id, role_id, input.access_level).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_documents(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Vec<Document>>, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_folder(&mut tx, id).await?;
    require_folder(&mut tx, caller.user_id, id, false).await?;
    let query = sql(&format!(
        "SELECT {DOCUMENT_COLUMNS} FROM {{prefix}}document d
        WHERE d.folder_id=? AND d.active=1 AND d.trashed_at IS NULL AND {DOCUMENT_VISIBLE}
        ORDER BY d.name,d.id"
    ));
    let rows = sqlx::query_as::<_, DocumentRow>(&query)
        .bind(id)
        .bind(caller.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(|row| document(row).map(|(document, _)| document))
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

struct Upload {
    folder_id: i32,
    name: String,
    mime_type: String,
    file: Bytes,
}

async fn read_upload(mut form: Multipart) -> Result<Upload, AppError> {
    let mut folder_id = None;
    let mut document = None;
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|_| invalid("Invalid multipart upload"))?
    {
        match field.name() {
            Some("folder_id") if folder_id.is_none() => {
                folder_id = field
                    .text()
                    .await
                    .ok()
                    .and_then(|value| value.parse::<i32>().ok())
                    .filter(|id| *id > 0);
                if folder_id.is_none() {
                    return Err(invalid("Invalid upload folder"));
                }
            }
            Some("file") if document.is_none() => {
                document = Some(read_file(field).await?);
            }
            _ => return Err(invalid("Expected one folder_id and one file")),
        }
    }
    let (Some(folder_id), Some((name, mime_type, file))) = (folder_id, document) else {
        return Err(invalid("Expected one folder_id and one file"));
    };
    Ok(Upload {
        folder_id,
        name,
        mime_type,
        file,
    })
}

/// One uploaded file: its name without any path, its media type and its
/// bytes, at most `MAX_FILE_BYTES`.
async fn read_file(
    field: axum::extract::multipart::Field<'_>,
) -> Result<(String, String, Bytes), AppError> {
    let name = field
        .file_name()
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if name.is_empty() || name.chars().count() > 255 || name.chars().any(char::is_control) {
        return Err(invalid("Invalid document name"));
    }
    let mime = field
        .content_type()
        .unwrap_or("application/octet-stream")
        .to_owned();
    if mime.len() > 100 {
        return Err(invalid("Invalid document media type"));
    }
    let bytes = field
        .bytes()
        .await
        .map_err(|_| invalid("Invalid multipart file"))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(invalid("Document must be at most 10 MiB"));
    }
    Ok((name, mime, bytes))
}

async fn upload(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<Document>), AppError> {
    let input = read_upload(form.map_err(|_| invalid("Expected a multipart upload"))?).await?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_folder(&mut tx, input.folder_id).await?;
    require_folder(&mut tx, caller.user_id, input.folder_id, true).await?;
    let key = Uuid::new_v4();
    state.document_storage.store(key, &input.file).await?;
    let created = insert_document(&mut tx, caller.user_id, &input, &key.to_string()).await;
    let document = match created {
        Ok(document) => document,
        Err(error) => {
            let _ = state.document_storage.remove(key).await;
            return Err(error);
        }
    };
    // A lost connection while acknowledging COMMIT can leave a committed row.
    // Keep its file in this case so an acknowledged retry cannot destroy data.
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(document)))
}

async fn download(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Response, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (document, key) = load_document(&mut tx, id).await?;
    lock_folder(&mut tx, document.folder_id).await?;
    // A file shared on its own opens without its folder, as in Google Drive.
    if !trash::shared_directly(&mut tx, caller.user_id, id).await? {
        require_folder(&mut tx, caller.user_id, document.folder_id, false).await?;
        permissions::require_visible(&mut tx, caller.user_id, id).await?;
    }
    let key = Uuid::parse_str(&key)
        .map_err(|_| AppError::Internal("Invalid stored document key".into()))?;
    let expected = usize::try_from(document.size)
        .map_err(|_| AppError::Internal("Invalid stored document size".into()))?;
    let file = state.document_storage.read(key, expected).await?;
    let email: String = sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id = ?"))
        .bind(caller.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    audit::record(
        &mut tx,
        caller.user_id,
        "download",
        "document",
        id,
        None,
        None,
    )
    .await?;
    let event = state
        .events
        .stage(
            &mut *tx,
            Some(&email),
            DomainEvent::DocumentDownloaded {
                document_id: id as u64,
            },
        )
        .await?;
    tx.commit().await.map_err(database_error)?;
    state.events.dispatch(event);
    Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, "attachment")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(file))
        .map_err(|_| AppError::Internal("Document response could not be built".into()))
}

async fn delete_document(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (document, _) = load_document(&mut tx, id).await?;
    lock_folder(&mut tx, document.folder_id).await?;
    permissions::require_change(&mut tx, caller.user_id, &document).await?;
    // To the trash: it is gone for good after `TRASH_DAYS` (#427).
    sqlx::query(&sql(
        "UPDATE {prefix}document SET trashed_at=UTC_TIMESTAMP(), trashed_by=?, updated_at=UTC_TIMESTAMP()
         WHERE id=?",
    ))
    .bind(caller.user_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        caller.user_id,
        "delete",
        "document",
        id,
        Some(json!(document)),
        Some(json!({"trashed":true})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lock_folder(tx: &mut Tx<'_>, id: i32) -> Result<Option<i32>, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT department_id FROM {prefix}folder WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Folder"))
}

async fn folder_level(tx: &mut Tx<'_>, user: i32, id: i32) -> Result<Option<Grant>, AppError> {
    Ok(access::load(tx, user).await?.level(id))
}

async fn require_folder(tx: &mut Tx<'_>, user: i32, id: i32, edit: bool) -> Result<(), AppError> {
    match folder_level(tx, user, id).await? {
        None => Err(AppError::NotFound("Folder")),
        Some(level) if edit && !level.can_write() => Err(AppError::Forbidden),
        _ => Ok(()),
    }
}

async fn is_admin(tx: &mut Tx<'_>, user: i32) -> Result<bool, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT type = 'admin' FROM {prefix}app_user WHERE id=? AND active=1 FOR UPDATE",
    ))
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::Unauthenticated)
}

/// The administrator, or the head of the folder's department.
async fn require_folder_manager(
    tx: &mut Tx<'_>,
    user: i32,
    department: Option<i32>,
) -> Result<(), AppError> {
    let allowed: bool = sqlx::query_scalar(&sql("SELECT type='admin' OR
         (is_department_head=1 AND department_id IS NOT NULL AND department_id <=> ?)
         FROM {prefix}app_user WHERE id=? AND active=1 FOR UPDATE"))
    .bind(department)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .unwrap_or(false);
    if allowed {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

/// The legacy role-grant endpoints cannot be used to open a private drive.
/// Its owner (or an owner-level grantee) controls permissions there. Shared
/// drives retain administrator and department-head access to this endpoint.
async fn require_role_grant_manager(
    tx: &mut Tx<'_>,
    user: i32,
    folder: i32,
    department: Option<i32>,
) -> Result<(), AppError> {
    let access = access::load(tx, user).await?;
    if access
        .folders
        .get(&access.root(folder))
        .is_some_and(|root| root.drive_owner.is_some())
    {
        return match access.level(folder) {
            Some(Grant::Owner) => Ok(()),
            Some(_) => Err(AppError::Forbidden),
            None => Err(AppError::NotFound("Folder")),
        };
    }
    require_folder_manager(tx, user, department).await
}

async fn check_role(tx: &mut Tx<'_>, role: i32, department: Option<i32>) -> Result<(), AppError> {
    let role_department: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT department_id FROM {prefix}role WHERE id=? FOR UPDATE",
    ))
    .bind(role)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Role"))?;
    if department.is_some() && role_department.is_some() && role_department != department {
        return Err(AppError::Forbidden);
    }
    Ok(())
}

async fn save_permission(
    tx: &mut Tx<'_>,
    user: i32,
    id: i32,
    role: i32,
    grant: Grant,
) -> Result<(), AppError> {
    let before: Option<String> = sqlx::query_scalar(&sql("SELECT CAST(access_level AS CHAR) FROM {prefix}folder_permission WHERE folder_id=? AND role_id=?"))
        .bind(id).bind(role).fetch_optional(&mut **tx).await.map_err(database_error)?;
    if before.as_deref() != Some(grant.value()) {
        sqlx::query(&sql(
            "INSERT INTO {prefix}folder_permission (folder_id,role_id,access_level) VALUES (?,?,?)
                     ON DUPLICATE KEY UPDATE access_level=VALUES(access_level)",
        ))
        .bind(id)
        .bind(role)
        .bind(grant.value())
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
        audit::record(
            tx,
            user,
            if before.is_some() { "update" } else { "create" },
            "folder_permission",
            id,
            before.map(|level| json!({"role_id":role,"access_level":level})),
            Some(json!({"role_id":role,"access_level":grant.value()})),
        )
        .await?;
    }
    Ok(())
}

async fn insert_document(
    tx: &mut Tx<'_>,
    user: i32,
    input: &Upload,
    key: &str,
) -> Result<Document, AppError> {
    let result = sqlx::query(&sql("INSERT INTO {prefix}document (folder_id,name,file_path,mime_type,size_bytes,owner_id,active,created_at,updated_at)
        VALUES (?,?,?,?,?,?,1,UTC_TIMESTAMP(),UTC_TIMESTAMP())"))
        .bind(input.folder_id).bind(&input.name).bind(key).bind(&input.mime_type).bind(input.file.len() as i64).bind(user)
        .execute(&mut **tx).await.map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    let (created, _) = load_document(tx, id).await?;
    audit::record(
        tx,
        user,
        "create",
        "document",
        id,
        None,
        Some(json!(created)),
    )
    .await?;
    Ok(created)
}

async fn load_document(tx: &mut Tx<'_>, id: i32) -> Result<(Document, String), AppError> {
    let query = sql(&format!(
        "SELECT {DOCUMENT_COLUMNS} FROM {{prefix}}document d
        WHERE d.id=? AND d.active=1 AND d.trashed_at IS NULL FOR UPDATE"
    ));
    let row = sqlx::query_as::<_, DocumentRow>(&query)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Document"))?;
    document(row)
}

fn record_id(value: u64) -> Result<i32, AppError> {
    i32::try_from(value).map_err(|_| AppError::Internal("Invalid inserted ID".into()))
}

/// One CSV cell for Spanish-locale spreadsheets (`;` separator). Text that
/// starts like a formula is neutralized, so opening the file runs nothing.
pub(crate) fn csv_text(value: &str) -> String {
    let mut escaped = String::new();
    if value.trim_start().starts_with(['=', '+', '-', '@']) {
        escaped.push('\'');
    }
    escaped.push_str(value);
    if escaped.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", escaped.replace('"', "\"\""))
    } else {
        escaped
    }
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}
fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Document database operation failed".into())
}
fn write_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_foreign_key_violation())
    {
        return invalid("Folder reference does not exist");
    }
    // A folder in the trash keeps its name until it is deleted for good.
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        return AppError::Conflict {
            code: "FOLDER_NAME_CONFLICT",
            message: "There is already a folder with that name here or in the trash",
        };
    }
    database_error(error)
}
