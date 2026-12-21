//! Processes people start and abandon, and procedures that fail. They go to
//! the same `audit_log` as the completed actions, for employees and
//! administrators only: customers are never recorded (AUD-03).

use axum::{
    Json,
    extract::{Request, State, rejection::JsonRejection},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::MySqlPool;

use super::db_error;
use crate::{
    AppState,
    auth::{EmployeeAccess, access_user_id},
    error::AppError,
    tables::sql,
};

/// What happened to a process. It is the `action` of the audit entry.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Started,
    Abandoned,
    Failed,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Abandoned => "abandoned",
            Self::Failed => "failed",
        }
    }
}

/// Writes one entry. The block goes in `entity` and the process and its
/// detail in `data_after`. The `SELECT` only matches active employees and
/// administrators, so a customer can never be stored, whoever calls this.
async fn record(
    database: &MySqlPool,
    user_id: i32,
    outcome: Outcome,
    block: &str,
    process: &str,
    detail: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(&sql(
        "INSERT INTO {prefix}audit_log (user_id, action, entity, data_after, occurred_at)
         SELECT id, ?, ?, ?, UTC_TIMESTAMP(3) FROM {prefix}app_user
         WHERE id = ? AND active = 1 AND type IN ('employee', 'admin')",
    ))
    .bind(outcome.as_str())
    .bind(block)
    .bind(json!({ "process": process, "detail": detail }).to_string())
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
        // The process is cut at the block so record ids never reach the log.
        let process = format!("{method} {block}");
        let detail = format!("HTTP {}", response.status().as_u16());
        if record(
            &state.database,
            user,
            Outcome::Failed,
            &block,
            &process,
            Some(&detail),
        )
        .await
        .is_err()
        {
            eprintln!("audit log: could not record a failed request");
        }
    }
    response
}

/// The part of the application a path belongs to: `/api/v1/shipments/4` is
/// `shipments`.
pub(super) fn block_of(path: &str) -> String {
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
pub(super) struct Report {
    outcome: Outcome,
    block: String,
    process: String,
    detail: Option<String>,
}

/// `POST /api/v1/audit-log/processes`: lets the web and the app say that a
/// process started, was abandoned (the person left before finishing) or
/// failed on the client.
pub(super) async fn report(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Report>, JsonRejection>,
) -> Result<StatusCode, AppError> {
    let Json(report) = body?;
    let valid_block = !report.block.is_empty()
        && report.block.len() <= 50
        && report
            .block
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    let process = report.process.trim();
    if !valid_block
        || process.is_empty()
        || process.chars().count() > 100
        || report
            .detail
            .as_ref()
            .is_some_and(|detail| detail.chars().count() > 255)
    {
        return Err(AppError::InvalidRequest("Invalid process event".into()));
    }
    record(
        &state.database,
        caller.user_id,
        report.outcome,
        &report.block,
        process,
        report.detail.as_deref(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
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
}
