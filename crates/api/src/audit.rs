use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::{get, post},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use domain::events::{DomainEvent, StoredEvent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{MySql, Transaction};

use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

pub(crate) mod denied;
mod export;
pub(crate) mod process;
pub(crate) mod session;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/audit-log", get(list))
        .route("/api/v1/audit-log/export", get(export::export))
        .route("/api/v1/audit-log/processes", post(process::report))
}

/// Keep the audit insert in the same transaction as the domain operation.
pub(crate) async fn record(
    tx: &mut Transaction<'_, MySql>,
    actor: i32,
    action: &str,
    entity: &str,
    id: impl Into<i64>,
    before: Option<Value>,
    after: Option<Value>,
) -> Result<(), AppError> {
    insert(tx, actor, action, entity, Some(id.into()), before, after).await
}

/// Like [`record_unnumbered`], inside the caller's transaction. Needed when
/// that transaction locks the actor's `app_user` row: an insert on another
/// connection would wait for it through the log's foreign key.
pub(crate) async fn record_unnumbered_in(
    tx: &mut Transaction<'_, MySql>,
    actor: i32,
    action: &str,
    entity: &str,
    after: Value,
) -> Result<(), AppError> {
    insert(tx, actor, action, entity, None, None, Some(after)).await
}

/// Like [`record`], for entries that may have no record id.
async fn insert(
    tx: &mut Transaction<'_, MySql>,
    actor: i32,
    action: &str,
    entity: &str,
    id: Option<i64>,
    before: Option<Value>,
    after: Option<Value>,
) -> Result<(), AppError> {
    sqlx::query(&sql("INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_before, data_after, occurred_at)
                 VALUES (?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(3))"))
        .bind(actor)
        .bind(action)
        .bind(entity)
        .bind(id)
        .bind(before.map(|value| value.to_string()))
        .bind(after.map(|value| value.to_string()))
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    Ok(())
}

/// An entry about no single row, such as the mail allowlist or a refused
/// message. Written on its own, outside any business transaction.
pub(crate) async fn record_unnumbered(
    database: &sqlx::MySqlPool,
    actor: i32,
    action: &str,
    entity: &str,
    after: Value,
) -> Result<(), AppError> {
    sqlx::query(&sql("INSERT INTO {prefix}audit_log (user_id, action, entity, entity_id, data_after, occurred_at)
                 VALUES (?, ?, ?, NULL, ?, UTC_TIMESTAMP(3))"))
        .bind(actor)
        .bind(action)
        .bind(entity)
        .bind(after.to_string())
        .execute(database)
        .await
        .map_err(db_error)?;
    Ok(())
}

/// When authentication runs in its own process, only the Management worker
/// writes the audit table. The mutation and the audit event commit together.
pub(crate) async fn record_auth(
    state: &AppState,
    tx: &mut Transaction<'_, MySql>,
    user_id: i32,
    action: &str,
    entity: &str,
    entity_id: impl Into<Option<i32>>,
    (before, after): (Option<Value>, Option<Value>),
) -> Result<(), AppError> {
    let entity_id = entity_id.into();
    if !state.auth_only {
        let id = entity_id.map(i64::from);
        return insert(tx, user_id, action, entity, id, before, after).await;
    }
    state
        .events
        .stage(
            &mut **tx,
            None,
            DomainEvent::UserAuditRecorded {
                user_id,
                action: action.to_owned(),
                entity: entity.to_owned(),
                entity_id,
                before: before.map(|value| value.to_string()),
                after: after.map(|value| value.to_string()),
            },
        )
        .await?;
    Ok(())
}

pub(crate) async fn handle_auth_event(
    database: &sqlx::MySqlPool,
    stored: StoredEvent,
) -> Result<(), AppError> {
    let DomainEvent::UserAuditRecorded {
        user_id,
        action,
        entity,
        entity_id,
        before,
        after,
    } = stored.envelope.event
    else {
        return Ok(());
    };
    let mut tx = database.begin().await.map_err(db_error)?;
    let receipt = sqlx::query(&sql(
        "INSERT IGNORE INTO {prefix}event_receipt (consumer, event_id) VALUES ('management-auth-audit',?)",
    ))
    .bind(stored.id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    if receipt.rows_affected() != 0 {
        sqlx::query(&sql(
            "INSERT INTO {prefix}audit_log (user_id,action,entity,entity_id,data_before,data_after,occurred_at)
             VALUES (?,?,?,?,?,?,?)",
        ))
        .bind(user_id).bind(action).bind(entity).bind(entity_id).bind(before).bind(after)
        .bind(sql_instant(stored.envelope.occurred_at))
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    user: Option<i32>,
    entity: Option<String>,
    action: Option<String>,
    result: Option<Outcome>,
    from: Option<String>,
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

#[derive(Serialize)]
pub(crate) struct Entry {
    id: i64,
    user_id: i32,
    /// Who acted, so the log can be read without looking up ids.
    user_email: String,
    action: String,
    entity: String,
    entity_id: Option<i64>,
    /// Name of the process, for the entries about started, abandoned or
    /// failed processes.
    process: Option<String>,
    #[serde(with = "domain::time::madrid")]
    occurred_at: DateTime<Utc>,
}

/// Whether an entry is a success or an error, for the `result` filter.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Success,
    Error,
}

impl Outcome {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Error => "error",
        }
    }
}

/// The actions that are errors: a refused request, a wrong password and a
/// failed procedure. Every other action is a success.
const ERROR_ACTIONS: [&str; 3] = ["denied", "login_failed", "failed"];

/// The filters of a search, checked.
pub(crate) struct Criteria {
    user: Option<i32>,
    entity: Option<String>,
    action: Option<String>,
    result: Option<Outcome>,
    from: Option<DateTime<Utc>>,
    before: Option<DateTime<Utc>>,
}

impl Criteria {
    fn new(
        user: Option<i32>,
        entity: Option<String>,
        action: Option<String>,
        result: Option<Outcome>,
        from: Option<&str>,
        before: Option<&str>,
    ) -> Result<Self, AppError> {
        if user.is_some_and(|id| id <= 0)
            || entity
                .as_ref()
                .is_some_and(|value| value.is_empty() || value.chars().count() > 50)
            || action
                .as_ref()
                .is_some_and(|value| value.is_empty() || value.chars().count() > 20)
        {
            return Err(AppError::InvalidRequest("Invalid audit filters".into()));
        }
        let from = date_filter(from)?;
        let before = date_filter(before)?;
        if matches!((&from, &before), (Some(from), Some(before)) if from >= before) {
            return Err(AppError::InvalidRequest("Invalid audit date range".into()));
        }
        Ok(Self {
            user,
            entity,
            action,
            result,
            from,
            before,
        })
    }
}

/// Who reads the log.
pub(crate) struct Reader {
    pub(crate) email: String,
}

/// Only an active administrator reads the log (the specification, "Security,
/// permissions and audit"). Heads of department no longer do.
async fn reader(state: &AppState, caller: &EmployeeAccess) -> Result<Reader, AppError> {
    let email = sqlx::query_scalar::<_, String>(&sql(
        "SELECT email FROM {prefix}app_user WHERE id = ? AND active = 1 AND type = 'admin'",
    ))
    .bind(caller.user_id)
    .fetch_optional(&state.database)
    .await
    .map_err(db_error)?
    .ok_or(AppError::Forbidden)?;
    Ok(Reader { email })
}

async fn list(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    filters: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<Entry>>, AppError> {
    let Query(filters) = filters?;
    let limit = filters.limit.unwrap_or(50);
    if limit == 0 || limit > 100 {
        return Err(AppError::InvalidRequest("Invalid audit filters".into()));
    }
    let criteria = Criteria::new(
        filters.user,
        filters.entity,
        filters.action,
        filters.result,
        filters.from.as_deref(),
        filters.before.as_deref(),
    )?;
    reader(&state, &caller).await?;
    search(
        &state,
        &criteria,
        u32::from(limit),
        filters.offset.unwrap_or_default(),
    )
    .await
    .map(Json)
}

/// The entries that match, newest first.
async fn search(
    state: &AppState,
    criteria: &Criteria,
    limit: u32,
    offset: u32,
) -> Result<Vec<Entry>, AppError> {
    let from = criteria.from.map(sql_instant);
    let before = criteria.before.map(sql_instant);
    let error = criteria.result.map(|result| result == Outcome::Error);
    // Fixed values, never user input, so they can be part of the text.
    let error_actions = ERROR_ACTIONS.map(|action| format!("'{action}'")).join(", ");
    // Expose activity metadata without disclosing the stored record snapshots.
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i32,
            String,
            String,
            String,
            Option<i64>,
            Option<String>,
            String,
        ),
    >(&sql(&format!(
        "SELECT a.id, a.user_id, actor.email, CAST(a.action AS CHAR), a.entity, a.entity_id,
                CAST(JSON_UNQUOTE(JSON_EXTRACT(a.data_after, '$.process')) AS CHAR),
                DATE_FORMAT(a.occurred_at, '%Y-%m-%d %H:%i:%s.%f')
         FROM {{prefix}}audit_log AS a
         JOIN {{prefix}}app_user AS actor ON actor.id = a.user_id
         WHERE (? IS NULL OR a.user_id = ?) AND (? IS NULL OR a.entity = ?)
           AND (? IS NULL OR a.action = ?)
           AND (? IS NULL OR (CAST(a.action AS CHAR) IN ({error_actions})) = ?)
           AND (? IS NULL OR a.occurred_at >= ?)
           AND (? IS NULL OR a.occurred_at < ?)
         ORDER BY a.occurred_at DESC, a.id DESC LIMIT ? OFFSET ?",
    )))
    .bind(criteria.user)
    .bind(criteria.user)
    .bind(&criteria.entity)
    .bind(&criteria.entity)
    .bind(&criteria.action)
    .bind(&criteria.action)
    .bind(error)
    .bind(error)
    .bind(&from)
    .bind(&from)
    .bind(&before)
    .bind(&before)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.database)
    .await
    .map_err(db_error)?;

    rows.into_iter()
        .map(
            |(id, user_id, user_email, action, entity, entity_id, process, instant)| {
                let occurred_at = NaiveDateTime::parse_from_str(&instant, "%Y-%m-%d %H:%M:%S%.f")
                    .map_err(|_| {
                        AppError::Internal("Invalid audit timestamp in the database".into())
                    })?
                    .and_utc();
                Ok(Entry {
                    id,
                    user_id,
                    user_email,
                    action,
                    entity,
                    entity_id,
                    process,
                    occurred_at,
                })
            },
        )
        .collect()
}

fn date_filter(value: Option<&str>) -> Result<Option<DateTime<Utc>>, AppError> {
    value
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|date| date.with_timezone(&Utc))
                .map_err(|_| {
                    AppError::InvalidRequest("Audit dates must be ISO 8601 with an offset".into())
                })
        })
        .transpose()
}

/// `occurred_at` is a UTC `DATETIME(3)`.
fn sql_instant(value: DateTime<Utc>) -> String {
    value.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

fn db_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Audit database operation failed".into())
}
