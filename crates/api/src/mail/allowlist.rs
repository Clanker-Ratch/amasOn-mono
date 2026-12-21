//! The administrator's list of outside domains and addresses mail may be
//! exchanged with (#552). The rule that reads it is in `external`.

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use super::external::{ALLOW_KEY, Entry};
use crate::AppState;
use crate::audit;
use crate::auth::EmployeeAccess;
use crate::error::AppError;
use crate::tables::sql;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AllowedEntry {
    pub entry: String,
    /// `domain` or `address`.
    pub kind: &'static str,
}

impl From<&Entry> for AllowedEntry {
    fn from(entry: &Entry) -> Self {
        Self {
            entry: entry.as_str().to_owned(),
            kind: if entry.is_domain() {
                "domain"
            } else {
                "address"
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewEntry {
    entry: String,
}

/// Only the administrator manages the list: it decides who the whole
/// company may write to.
async fn require_admin(state: &AppState, caller: &EmployeeAccess) -> Result<(), AppError> {
    let admin: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE id = ? AND active = 1 AND type = 'admin')",
    ))
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(|_| AppError::Internal("Administrator lookup failed".into()))?;
    if admin {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

fn invalid_entry() -> AppError {
    AppError::Unprocessable {
        code: "INVALID_ALLOWLIST_ENTRY",
        message: "write a domain (partner.com) or an address (ana@partner.com)".to_owned(),
    }
}

/// `GET /api/v1/mail/allowlist`, sorted.
pub async fn list(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Vec<AllowedEntry>>, AppError> {
    require_admin(&state, &caller).await?;
    let entries: Vec<String> = sqlx::query_scalar(&sql(
        "SELECT setting_value FROM {prefix}setting WHERE setting_key LIKE ? ORDER BY setting_value",
    ))
    .bind(format!("{ALLOW_KEY}%"))
    .fetch_all(&state.database)
    .await
    .map_err(|_| AppError::Internal("Mail allowlist lookup failed".into()))?;
    Ok(Json(
        entries
            .iter()
            .filter_map(|entry| Entry::parse(entry))
            .map(|entry| AllowedEntry::from(&entry))
            .collect(),
    ))
}

/// `POST /api/v1/mail/allowlist` with `{"entry": "partner.com"}`.
pub async fn add(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<NewEntry>, JsonRejection>,
) -> Result<(StatusCode, Json<AllowedEntry>), AppError> {
    require_admin(&state, &caller).await?;
    let Json(body) = body?;
    let entry = Entry::parse(&body.entry).ok_or_else(invalid_entry)?;
    if state.mail.is_own_domain(entry.domain()) {
        return Err(AppError::Unprocessable {
            code: "OWN_DOMAIN",
            message: "mail inside the company is always allowed".to_owned(),
        });
    }
    let inserted = sqlx::query(&sql(
        "INSERT IGNORE INTO {prefix}setting (setting_key, setting_value, description, updated_by)
         VALUES (?, ?, 'Mail allowlist', ?)",
    ))
    .bind(entry.key())
    .bind(entry.as_str())
    .bind(caller.user_id)
    .execute(&state.database)
    .await
    .map_err(|_| AppError::Internal("Mail allowlist entry not saved".into()))?
    .rows_affected();
    if inserted == 0 {
        return Err(AppError::Conflict {
            code: "ALREADY_ALLOWED",
            message: "that entry is already on the list",
        });
    }
    let saved = AllowedEntry::from(&entry);
    audit::record_unnumbered(
        &state.database,
        caller.user_id,
        "create",
        "mail_allowlist",
        serde_json::json!({"entry": saved.entry, "kind": saved.kind}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// `DELETE /api/v1/mail/allowlist/{entry}`
pub async fn remove(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<String>, PathRejection>,
) -> Result<StatusCode, AppError> {
    require_admin(&state, &caller).await?;
    let Path(raw) = path?;
    let entry = Entry::parse(&raw).ok_or(AppError::NotFound("allowlist entry"))?;
    let deleted = sqlx::query(&sql("DELETE FROM {prefix}setting WHERE setting_key = ?"))
        .bind(entry.key())
        .execute(&state.database)
        .await
        .map_err(|_| AppError::Internal("Mail allowlist entry not removed".into()))?
        .rows_affected();
    if deleted == 0 {
        return Err(AppError::NotFound("allowlist entry"));
    }
    audit::record_unnumbered(
        &state.database,
        caller.user_id,
        "delete",
        "mail_allowlist",
        serde_json::json!({"entry": entry.as_str()}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
