//! Incident tickets of the Help section (#509). Any logged-in account opens
//! one with a message and optional files. Each ticket gets the next number
//! and becomes a folder with that number inside "Claims", a shared folder of
//! the Administration department, holding the files and a CSV with the date
//! and time, the user and the message (PO, 2026-12-20). The folder is the
//! whole record: there is no ticket table, and the number is the highest
//! folder number in "Claims" plus one, worked out while that folder is
//! locked so two tickets never get the same one.

use std::collections::HashSet;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, State, multipart::MultipartRejection},
    http::StatusCode,
    routing::post,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use super::{
    DocumentStorage, MAX_FILE_BYTES, Tx, Upload, csv_text, database_error, insert_document,
    invalid, read_file, record_id, write_error,
};
use crate::{AppState, audit, auth::Account, error::AppError, tables::sql};

/// The shared folder that holds one folder per ticket.
pub(super) const CLAIMS_FOLDER: &str = "Claims";
/// The department that receives the tickets, by its name in `department`.
const ADMINISTRATION: &str = "Administración";
const MAX_FILES: usize = 5;
const MAX_MESSAGE: usize = 5000;
const CSV_HEADER: &str = "ticket;created_at;user;message";

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/help/tickets",
        post(create).layer(DefaultBodyLimit::max(MAX_FILES * MAX_FILE_BYTES + 65536)),
    )
}

#[derive(Serialize)]
struct Ticket {
    number: i64,
    #[serde(with = "domain::time::madrid")]
    created_at: DateTime<Utc>,
    attachments: usize,
}

struct Form {
    message: String,
    files: Vec<(String, String, Bytes)>,
}

async fn create(
    State(state): State<AppState>,
    caller: Account,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<Ticket>), AppError> {
    let form = read_form(form.map_err(|_| invalid("Expected a multipart form"))?).await?;
    let user = caller.user_id();
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let email: String = sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id = ?"))
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    let (claims, department) = claims_folder(&mut tx, user).await?;
    let number = next_number(&mut tx, claims).await?;
    let folder_id = ticket_folder(&mut tx, user, claims, department, number).await?;
    let created_at = Utc::now();

    let csv_name = format!("ticket-{number}.csv");
    let mut taken = HashSet::from([csv_name.to_lowercase()]);
    let mut uploads = vec![Upload {
        folder_id,
        name: csv_name,
        mime_type: "text/csv".into(),
        file: Bytes::from(render_csv(number, &created_at, &email, &form.message)),
    }];
    for (name, mime_type, file) in form.files {
        uploads.push(Upload {
            folder_id,
            name: unique_name(&name, &mut taken),
            mime_type,
            file,
        });
    }
    let mut keys = Vec::with_capacity(uploads.len());
    for upload in &uploads {
        let key = Uuid::new_v4();
        insert_document(&mut tx, user, upload, &key.to_string()).await?;
        keys.push(key);
    }
    let attachments = uploads.len() - 1;
    audit::record(
        &mut tx,
        user,
        "create",
        "ticket",
        number,
        None,
        Some(json!({
            "number": number,
            "folder_id": folder_id,
            "attachments": uploads[1..].iter().map(|upload| &upload.name).collect::<Vec<_>>(),
        })),
    )
    .await?;

    // Files first, rows last: a failed store leaves neither behind.
    let storage = &state.document_storage;
    for (index, (key, upload)) in keys.iter().zip(&uploads).enumerate() {
        if let Err(error) = storage.store(*key, &upload.file).await {
            for key in &keys[..=index] {
                let _ = storage.remove(*key).await;
            }
            return Err(error.into());
        }
    }
    // A lost connection while acknowledging COMMIT can leave committed rows,
    // so the files stay, as for any upload.
    tx.commit().await.map_err(database_error)?;
    Ok((
        StatusCode::CREATED,
        Json(Ticket {
            number,
            created_at,
            attachments,
        }),
    ))
}

async fn read_form(mut form: Multipart) -> Result<Form, AppError> {
    let mut message = None;
    let mut files = Vec::new();
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|_| invalid("Invalid multipart form"))?
    {
        match field.name() {
            Some("message") if message.is_none() => {
                let text = field
                    .text()
                    .await
                    .map_err(|_| invalid("Invalid ticket message"))?;
                message = Some(validate_message(&text)?);
            }
            Some("files") if files.len() < MAX_FILES => files.push(read_file(field).await?),
            Some("files") => {
                return Err(invalid("A ticket takes at most 5 files"));
            }
            _ => return Err(invalid("Expected one message and up to 5 files")),
        }
    }
    let message = message.ok_or_else(|| invalid("The ticket needs a message"))?;
    Ok(Form { message, files })
}

fn validate_message(text: &str) -> Result<String, AppError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid("The ticket needs a message"));
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(invalid("The message must be at most 5000 characters"));
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(invalid("The message has invalid characters"));
    }
    Ok(text.to_owned())
}

/// "Claims" and its department, created with an edit grant for the
/// department on the first ticket. The row stays locked until the commit,
/// which serializes the ticket numbers.
async fn claims_folder(tx: &mut Tx<'_>, user: i32) -> Result<(i32, i32), AppError> {
    let department: i32 =
        sqlx::query_scalar(&sql("SELECT id FROM {prefix}department WHERE name = ?"))
            .bind(ADMINISTRATION)
            .fetch_optional(&mut **tx)
            .await
            .map_err(database_error)?
            .ok_or_else(|| AppError::Internal("The Administration department is missing".into()))?;
    let existing: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}folder WHERE parent_folder_id IS NULL AND drive_owner_id IS NULL
         AND name = ? ORDER BY id LIMIT 1 FOR UPDATE",
    ))
    .bind(CLAIMS_FOLDER)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    if let Some(id) = existing {
        return Ok((id, department));
    }
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}folder (name,parent_folder_id,department_id,customer_id,owner_id,created_at)
         VALUES (?,NULL,?,NULL,?,UTC_TIMESTAMP())",
    ))
    .bind(CLAIMS_FOLDER)
    .bind(department)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}folder_grant (folder_id,scope,user_id,department_id,access_level)
         VALUES (?,'department',NULL,?,'edit')",
    ))
    .bind(id)
    .bind(department)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    audit::record(
        tx,
        user,
        "create",
        "folder",
        id,
        None,
        Some(json!({"name": CLAIMS_FOLDER, "parent_id": null, "department_id": department})),
    )
    .await?;
    Ok((id, department))
}

/// One more than the highest numbered folder in "Claims", trashed ones
/// included, so a number is never given twice.
async fn next_number(tx: &mut Tx<'_>, claims: i32) -> Result<i64, AppError> {
    let highest: i64 = sqlx::query_scalar(&sql(
        "SELECT CAST(COALESCE(MAX(CAST(name AS UNSIGNED)), 0) AS SIGNED) FROM {prefix}folder
         WHERE parent_folder_id = ? AND name REGEXP '^[0-9]{1,9}$'",
    ))
    .bind(claims)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(highest + 1)
}

async fn ticket_folder(
    tx: &mut Tx<'_>,
    user: i32,
    claims: i32,
    department: i32,
    number: i64,
) -> Result<i32, AppError> {
    let name = number.to_string();
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}folder (name,parent_folder_id,department_id,customer_id,owner_id,created_at)
         VALUES (?,?,?,NULL,?,UTC_TIMESTAMP())",
    ))
    .bind(&name)
    .bind(claims)
    .bind(department)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    audit::record(
        tx,
        user,
        "create",
        "folder",
        id,
        None,
        Some(json!({"name": name, "parent_id": claims, "department_id": department})),
    )
    .await?;
    Ok(id)
}

fn render_csv(number: i64, created_at: &DateTime<Utc>, user: &str, message: &str) -> Vec<u8> {
    let row = [
        number.to_string(),
        domain::time::to_madrid_string(created_at),
        user.to_owned(),
        message.to_owned(),
    ]
    .map(|value| csv_text(&value))
    .join(";");
    format!("\u{feff}{CSV_HEADER}\r\n{row}\r\n").into_bytes()
}

/// The file's name, or "name (2).ext" and so on when the ticket already has
/// a file with that name.
fn unique_name(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let mut candidate = name.to_owned();
    let mut copy = 1;
    while !taken.insert(candidate.to_lowercase()) {
        copy += 1;
        candidate = format!("{stem} ({copy}){extension}");
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn the_csv_has_the_date_the_user_and_the_message() {
        let at = Utc.with_ymd_and_hms(2026, 12, 20, 12, 30, 0).unwrap();
        let csv =
            String::from_utf8(render_csv(7, &at, "ana@example.com", "Broken; box\n=1+1")).unwrap();
        assert_eq!(
            csv,
            "\u{feff}ticket;created_at;user;message\r\n7;2026-12-20T13:30:00+01:00;ana@example.com;\"Broken; box\n=1+1\"\r\n"
        );
        let formula = String::from_utf8(render_csv(1, &at, "a@b.c", "=HYPERLINK(1)")).unwrap();
        assert!(formula.ends_with(";'=HYPERLINK(1)\r\n"));
    }

    #[test]
    fn repeated_file_names_get_a_counter() {
        let mut taken = HashSet::from(["ticket-1.csv".to_owned()]);
        assert_eq!(unique_name("photo.jpg", &mut taken), "photo.jpg");
        assert_eq!(unique_name("Photo.JPG", &mut taken), "Photo (2).JPG");
        assert_eq!(unique_name("photo.jpg", &mut taken), "photo (3).jpg");
        assert_eq!(unique_name("ticket-1.csv", &mut taken), "ticket-1 (2).csv");
        assert_eq!(unique_name("README", &mut taken), "README");
        assert_eq!(unique_name(".env", &mut taken), ".env");
        assert_eq!(unique_name(".env", &mut taken), ".env (2)");
    }

    #[test]
    fn messages_are_trimmed_and_checked() {
        assert_eq!(
            validate_message("  The parcel\r\narrived broken\t ").unwrap(),
            "The parcel\r\narrived broken"
        );
        assert!(validate_message("   ").is_err());
        assert!(validate_message("bad\u{0}byte").is_err());
        assert!(validate_message(&"a".repeat(MAX_MESSAGE)).is_ok());
        assert!(validate_message(&"a".repeat(MAX_MESSAGE + 1)).is_err());
    }
}
