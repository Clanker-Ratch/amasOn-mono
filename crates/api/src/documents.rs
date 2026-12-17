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
use domain::events::DomainEvent;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{MySql, Transaction};
use uuid::Uuid;

pub(crate) mod billing;
mod grants;
mod organization;
mod permissions;
use files_service::{DocumentStorage, MAX_FILE_BYTES};
use permissions::DOCUMENT_VISIBLE;

use crate::{
    AppState, audit,
    auth::{EmployeeAccess, RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

struct ManageFolders;

impl RoutePermission for ManageFolders {
    const CODE: &'static str = "folders.manage";
}

type Tx<'a> = Transaction<'a, MySql>;
type FolderRow = (i32, Option<i32>, String, Option<i32>, i32);
type DocumentRow = (i32, i32, String, String, i64, String, String, String);

// Folder grants apply through a role held by the employee, where a folder or
// role scoped to a department also requires the employee to belong to it, or
// through `folder_grant` (#406): to the employee, their department or the
// whole company, which also opens a folder of another department.
// An administrator can edit every folder of every department, and whoever
// may issue billing documents (`billing.issue`, with the same department
// rules as `EmployeeAccess::allows`) can read the shared folders that
// `billing` fills.
const FOLDER_ACCESS: &str = "SELECT f.id, f.parent_folder_id, f.name, f.department_id,
    CASE WHEN u.type = 'admin' THEN 2 ELSE GREATEST(
      CASE WHEN f.parent_folder_id IS NULL AND f.department_id IS NULL
        AND f.name IN ('Delivery notes', 'Invoices') AND EXISTS(
          SELECT 1 FROM {prefix}user_role bur JOIN {prefix}role br ON br.id = bur.role_id
          JOIN {prefix}role_permission brp ON brp.role_id = br.id
          JOIN {prefix}permission bp ON bp.id = brp.permission_id
          WHERE bur.user_id = u.id AND bp.code = 'billing.issue'
            AND (br.department_id IS NULL OR br.department_id = u.department_id)
            AND (bp.department_id IS NULL OR bp.department_id = u.department_id))
        THEN 1 ELSE 0 END,
      COALESCE((SELECT MAX(CASE fp.access_level WHEN 'edit' THEN 2 WHEN 'view' THEN 1 ELSE 0 END)
      FROM {prefix}folder_permission fp JOIN {prefix}user_role ur ON ur.role_id = fp.role_id AND ur.user_id = u.id
      JOIN {prefix}role r ON r.id = fp.role_id WHERE fp.folder_id = f.id
        AND (r.department_id IS NULL OR r.department_id = u.department_id)
        AND (f.department_id IS NULL OR f.department_id = u.department_id)), 0),
      COALESCE((SELECT MAX(CASE g.access_level WHEN 'edit' THEN 2 ELSE 1 END)
      FROM {prefix}folder_grant g WHERE g.folder_id = f.id AND (g.scope = 'company'
        OR (g.scope = 'user' AND g.user_id = u.id)
        OR (g.scope = 'department' AND g.department_id = u.department_id))), 0)) END AS grant_level
    FROM {prefix}folder f JOIN {prefix}app_user u ON u.id = ? AND u.active = 1
    WHERE (u.type = 'admin' OR f.department_id IS NULL OR f.department_id = u.department_id
      OR EXISTS(SELECT 1 FROM {prefix}folder_grant g WHERE g.folder_id = f.id AND (g.scope = 'company'
        OR (g.scope = 'user' AND g.user_id = u.id)
        OR (g.scope = 'department' AND g.department_id = u.department_id))))";

const DOCUMENT_COLUMNS: &str = "d.id, d.folder_id, d.name, d.mime_type, d.size_bytes,
    (SELECT u.email FROM {prefix}app_user u WHERE u.id = d.owner_id),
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
            axum::routing::delete(delete_document),
        )
        .route("/api/v1/documents/{id}/download", get(download))
        .merge(organization::routes())
        .merge(permissions::routes())
        .merge(grants::routes())
        .merge(billing::routes())
}

#[derive(Serialize)]
struct Folder {
    id: i32,
    parent_id: Option<i32>,
    name: String,
    can_edit: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewFolder {
    parent_id: Option<i32>,
    name: String,
    department_id: Option<i32>,
    customer_id: Option<i32>,
    editor_role_id: i32,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Grant {
    View,
    Edit,
}

impl Grant {
    fn value(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Edit => "edit",
        }
    }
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
    owner: String,
    #[serde(with = "domain::time::madrid")]
    created_at: DateTime<Utc>,
}

fn document(row: DocumentRow) -> Result<(Document, String), AppError> {
    let (id, folder_id, name, mime_type, size, owner, created_at, key) = row;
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
    let query = sql(&format!(
        "SELECT * FROM ({FOLDER_ACCESS}) visible WHERE grant_level > 0 ORDER BY name, id"
    ));
    let rows = sqlx::query_as::<_, FolderRow>(&query)
        .bind(caller.user_id)
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, parent_id, name, _, level)| Folder {
                id,
                parent_id,
                name,
                can_edit: level == 2,
            })
            .collect(),
    ))
}

async fn create_folder(
    State(state): State<AppState>,
    access: RequirePermission<ManageFolders>,
    body: Result<Json<NewFolder>, JsonRejection>,
) -> Result<(StatusCode, Json<Folder>), AppError> {
    let caller = access.employee;
    let Json(input) = body.map_err(|_| invalid("Invalid folder request"))?;
    let name = input.name.trim();
    if name.is_empty()
        || name.chars().count() > 150
        || name.chars().any(char::is_control)
        || input.editor_role_id <= 0
    {
        return Err(invalid("Invalid folder details"));
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let admin = is_admin(&mut tx, caller.user_id).await?;
    let department = if let Some(parent_id) = input.parent_id {
        let department = lock_folder(&mut tx, parent_id).await?;
        if input.department_id.is_some() && department != input.department_id {
            return Err(invalid("Subfolders must use their parent's department"));
        }
        if !admin {
            require_folder(&mut tx, caller.user_id, parent_id, true).await?;
            let holds_parent_grant: bool = sqlx::query_scalar(&sql(
                "SELECT EXISTS(SELECT 1 FROM {prefix}folder_permission fp
                 JOIN {prefix}user_role ur ON ur.role_id = fp.role_id AND ur.user_id = ?
                 WHERE fp.folder_id = ? AND fp.role_id = ? AND fp.access_level = 'edit')",
            ))
            .bind(caller.user_id)
            .bind(parent_id)
            .bind(input.editor_role_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
            if !holds_parent_grant {
                return Err(AppError::Forbidden);
            }
        }
        department
    } else {
        if !admin {
            return Err(AppError::Forbidden);
        }
        input.department_id
    };
    check_role(&mut tx, input.editor_role_id, department).await?;

    let result = sqlx::query(&sql("INSERT INTO {prefix}folder (name,parent_folder_id,department_id,customer_id,owner_id,created_at)
                              VALUES (?,?,?,?,?,UTC_TIMESTAMP())"))
        .bind(name).bind(input.parent_id).bind(department).bind(input.customer_id).bind(caller.user_id)
        .execute(&mut *tx).await.map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    save_permission(
        &mut tx,
        caller.user_id,
        id,
        input.editor_role_id,
        Grant::Edit,
    )
    .await?;
    audit::record(&mut tx, caller.user_id, "create", "folder", id, None,
        Some(json!({"name":name,"parent_id":input.parent_id,"customer_id":input.customer_id,"department_id":department}))).await?;
    let can_edit = folder_level(&mut tx, caller.user_id, id).await? == 2;
    tx.commit().await.map_err(database_error)?;
    Ok((
        StatusCode::CREATED,
        Json(Folder {
            id,
            parent_id: input.parent_id,
            name: name.into(),
            can_edit,
        }),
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
    require_folder_manager(&mut tx, caller.user_id, department).await?;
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
        WHERE d.folder_id=? AND d.active=1 AND {DOCUMENT_VISIBLE} ORDER BY d.name,d.id"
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
                let name = field
                    .file_name()
                    .and_then(|name| name.rsplit(['/', '\\']).next())
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                if name.is_empty()
                    || name.chars().count() > 255
                    || name.chars().any(char::is_control)
                {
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
                document = Some((name, mime, bytes));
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
    require_folder(&mut tx, caller.user_id, document.folder_id, false).await?;
    permissions::require_visible(&mut tx, caller.user_id, id).await?;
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
    require_folder(&mut tx, caller.user_id, document.folder_id, true).await?;
    sqlx::query(&sql(
        "UPDATE {prefix}document SET active=0, updated_at=UTC_TIMESTAMP() WHERE id=?",
    ))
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
        Some(json!({"active":false})),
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

async fn folder_level(tx: &mut Tx<'_>, user: i32, id: i32) -> Result<i32, AppError> {
    let query = sql(&format!("{FOLDER_ACCESS} AND f.id = ?"));
    Ok(sqlx::query_as::<_, FolderRow>(&query)
        .bind(user)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?
        .map_or(0, |row| row.4))
}

async fn require_folder(tx: &mut Tx<'_>, user: i32, id: i32, edit: bool) -> Result<(), AppError> {
    match folder_level(tx, user, id).await? {
        0 => Err(AppError::NotFound("Folder")),
        1 if edit => Err(AppError::Forbidden),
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
        WHERE d.id=? AND d.active=1 FOR UPDATE"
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
    database_error(error)
}
