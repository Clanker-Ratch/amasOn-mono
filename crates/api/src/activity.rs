//! The superadmin's activity log: processes people start and abandon, and the
//! procedures that fail, for every employee and administrator. Customers are
//! never logged. It sits beside `audit_log`, which keeps the data changes
//! that heads of department read (AUD-03).

use axum::{
    Json, Router,
    extract::{FromRequestParts, Query, Request, State, rejection::QueryRejection},
    http::{StatusCode, request::Parts},
    middleware::Next,
    response::Response,
    routing::{get, post},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;

use crate::{
    AppState,
    auth::{EmployeeAccess, access_user_id},
    error::AppError,
    tables::sql,
};

mod export;

/// Permission code of the superadmin role. The administrator does not pass it
/// by being an administrator: a role must grant it.
const SUPERADMIN_LOG: &str = "superadmin.log";

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/activity-log/events", post(report))
        .route("/api/v1/superadmin/activity-log", get(list))
        .route(
            "/api/v1/superadmin/activity-log/export",
            get(export::export),
        )
}

/// What happened to a process.
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Started,
    Abandoned,
    Failed,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Abandoned => "abandoned",
            Self::Failed => "failed",
        }
    }
}

/// A caller whose roles grant `superadmin.log`.
pub(crate) struct Superadmin(pub(crate) EmployeeAccess);

impl FromRequestParts<AppState> for Superadmin {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let access = EmployeeAccess::from_request_parts(parts, state).await?;
        if !access.granted(&state.database, SUPERADMIN_LOG).await? {
            return Err(AppError::Forbidden);
        }
        Ok(Self(access))
    }
}

/// Writes one entry. The `SELECT` only matches employees and administrators,
/// so a customer's activity can never be stored, whoever calls this.
async fn record(
    database: &MySqlPool,
    user_id: i32,
    kind: Kind,
    block: &str,
    process: &str,
    detail: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(&sql(
        "INSERT INTO {prefix}activity_log (user_id, kind, block, process, detail, occurred_at)
         SELECT id, ?, ?, ?, ?, UTC_TIMESTAMP(3) FROM {prefix}app_user
         WHERE id = ? AND active = 1 AND type IN ('employee', 'admin')",
    ))
    .bind(kind.as_str())
    .bind(block)
    .bind(process)
    .bind(detail)
    .bind(user_id)
    .execute(database)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Records every request that ends in a server error as a failed procedure of
/// the person who made it. The log never changes the answer: if it cannot
/// write, the original response goes out anyway.
pub(crate) async fn capture_failures(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let user = access_user_id(request.headers(), &state).ok();
    let response = next.run(request).await;

    if let Some(user) = user.filter(|_| response.status().is_server_error()) {
        let block = block_of(&path);
        // The path is cut at the block so record ids never reach the log.
        let process = format!("{method} {block}");
        let detail = format!("HTTP {}", response.status().as_u16());
        if record(
            &state.database,
            user,
            Kind::Failed,
            &block,
            &process,
            Some(&detail),
        )
        .await
        .is_err()
        {
            eprintln!("activity log: could not record a failed request");
        }
    }
    response
}

/// The part of the application a path belongs to: `/api/v1/shipments/4` is
/// `shipments`.
fn block_of(path: &str) -> String {
    let rest = path
        .strip_prefix("/api/v1/")
        .unwrap_or(path.trim_start_matches('/'));
    let block: String = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .chars()
        .take(50)
        .collect();
    if block.is_empty() {
        "api".into()
    } else {
        block
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    kind: Kind,
    block: String,
    process: String,
    detail: Option<String>,
}

/// Lets the web and the app say that a process started, was abandoned (the
/// person left before finishing) or failed on the client.
async fn report(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Report>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Json(report) = body?;
    let valid_block = !report.block.is_empty()
        && report.block.len() <= 50
        && report
            .block
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !valid_block
        || report.process.trim().is_empty()
        || report.process.chars().count() > 100
        || report
            .detail
            .as_ref()
            .is_some_and(|d| d.chars().count() > 255)
    {
        return Err(AppError::InvalidRequest("Invalid activity event".into()));
    }
    record(
        &state.database,
        caller.user_id,
        report.kind,
        &report.block,
        report.process.trim(),
        report.detail.as_deref(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    user: Option<i32>,
    block: Option<String>,
    kind: Option<Kind>,
    from: Option<String>,
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

#[derive(Serialize)]
pub(crate) struct Entry {
    id: i64,
    user_id: i32,
    user_email: String,
    kind: String,
    block: String,
    process: String,
    detail: Option<String>,
    #[serde(with = "domain::time::madrid")]
    occurred_at: DateTime<Utc>,
}

/// The filters of a search, checked.
pub(crate) struct Criteria {
    user: Option<i32>,
    block: Option<String>,
    kind: Option<Kind>,
    from: Option<DateTime<Utc>>,
    before: Option<DateTime<Utc>>,
}

impl Criteria {
    fn new(
        user: Option<i32>,
        block: Option<String>,
        kind: Option<Kind>,
        from: Option<&str>,
        before: Option<&str>,
    ) -> Result<Self, AppError> {
        if user.is_some_and(|id| id <= 0)
            || block
                .as_ref()
                .is_some_and(|value| value.is_empty() || value.chars().count() > 50)
        {
            return Err(AppError::InvalidRequest("Invalid activity filters".into()));
        }
        let from = date_filter(from)?;
        let before = date_filter(before)?;
        if matches!((&from, &before), (Some(from), Some(before)) if from >= before) {
            return Err(AppError::InvalidRequest(
                "Invalid activity date range".into(),
            ));
        }
        Ok(Self {
            user,
            block,
            kind,
            from,
            before,
        })
    }
}

async fn list(
    State(state): State<AppState>,
    _superadmin: Superadmin,
    filters: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<Entry>>, AppError> {
    let Query(filters) = filters?;
    let limit = filters.limit.unwrap_or(50);
    if limit == 0 || limit > 100 {
        return Err(AppError::InvalidRequest("Invalid activity filters".into()));
    }
    let criteria = Criteria::new(
        filters.user,
        filters.block,
        filters.kind,
        filters.from.as_deref(),
        filters.before.as_deref(),
    )?;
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
    let kind = criteria.kind.map(Kind::as_str);
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i32,
            String,
            String,
            String,
            String,
            Option<String>,
            String,
        ),
    >(&sql(
        "SELECT a.id, a.user_id, actor.email, CAST(a.kind AS CHAR), a.block, a.process, a.detail,
                DATE_FORMAT(a.occurred_at, '%Y-%m-%d %H:%i:%s.%f')
         FROM {prefix}activity_log AS a
         JOIN {prefix}app_user AS actor ON actor.id = a.user_id
         WHERE (? IS NULL OR a.user_id = ?) AND (? IS NULL OR a.block = ?)
           AND (? IS NULL OR a.kind = ?) AND (? IS NULL OR a.occurred_at >= ?)
           AND (? IS NULL OR a.occurred_at < ?)
         ORDER BY a.occurred_at DESC, a.id DESC LIMIT ? OFFSET ?",
    ))
    .bind(criteria.user)
    .bind(criteria.user)
    .bind(&criteria.block)
    .bind(&criteria.block)
    .bind(kind)
    .bind(kind)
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
            |(id, user_id, user_email, kind, block, process, detail, instant)| {
                let occurred_at = NaiveDateTime::parse_from_str(&instant, "%Y-%m-%d %H:%M:%S%.f")
                    .map_err(|_| {
                        AppError::Internal("Invalid activity timestamp in the database".into())
                    })?
                    .and_utc();
                Ok(Entry {
                    id,
                    user_id,
                    user_email,
                    kind,
                    block,
                    process,
                    detail,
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
                    AppError::InvalidRequest(
                        "Activity dates must be ISO 8601 with an offset".into(),
                    )
                })
        })
        .transpose()
}

/// `occurred_at` is a UTC `DATETIME(3)`.
fn sql_instant(value: DateTime<Utc>) -> String {
    value.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

fn db_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Activity log database operation failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_the_first_segment_without_ids() {
        assert_eq!(block_of("/api/v1/shipments/42/cancel"), "shipments");
        assert_eq!(block_of("/api/v1/audit-log"), "audit-log");
        assert_eq!(block_of("/api/v1/"), "api");
        assert_eq!(block_of("/health"), "health");
    }

    #[test]
    fn rejects_bad_filters() {
        assert!(Criteria::new(Some(0), None, None, None, None).is_err());
        assert!(Criteria::new(None, Some(String::new()), None, None, None).is_err());
        assert!(Criteria::new(None, None, None, Some("yesterday"), None).is_err());
        assert!(
            Criteria::new(
                None,
                None,
                None,
                Some("2026-12-17T10:00:00+01:00"),
                Some("2026-12-17T09:00:00+01:00")
            )
            .is_err()
        );
        assert!(
            Criteria::new(Some(3), Some("mail".into()), Some(Kind::Failed), None, None).is_ok()
        );
    }
}
