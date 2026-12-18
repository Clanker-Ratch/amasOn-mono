//! Daily dashboard (PAN-01): what happened today and what is left to do, for
//! the home page of the management web. Each part shows only when the
//! caller holds the permission of the section it summarizes, so the same
//! route serves every role.

use axum::{Json, Router, extract::State, routing::get};
use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use sqlx::MySqlPool;

use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/dashboard/today", get(today))
}

#[derive(Serialize)]
struct Dashboard {
    /// The Madrid calendar day summarized, `YYYY-MM-DD`.
    date: String,
    /// With `shipments.manage`.
    #[serde(skip_serializing_if = "Option::is_none")]
    shipments: Option<ShipmentSummary>,
    /// With `billing.issue`.
    #[serde(skip_serializing_if = "Option::is_none")]
    invoices: Option<InvoiceSummary>,
    /// Every task the caller can act on, also those with nothing to do.
    pending: Vec<PendingTask>,
    /// Parts that could not be computed (`shipments`, `invoices` or a task
    /// code). One broken query must not take the whole Home down. Left out
    /// when everything worked, so the usual answer keeps its shape.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unavailable: Vec<&'static str>,
}

/// Shipments that reached each status today.
#[derive(Serialize)]
struct ShipmentSummary {
    registered: i64,
    delivered: i64,
    incidents: i64,
}

#[derive(Serialize)]
struct InvoiceSummary {
    /// Invoices issued today, voided ones left out.
    issued: i64,
    issued_cents: i64,
    /// Every overdue invoice, whatever its issue date.
    overdue: i64,
}

#[derive(Serialize)]
struct PendingTask {
    task: &'static str,
    count: i64,
}

/// A task of the pending inbox: who sees it and how many are left.
struct Task {
    task: &'static str,
    /// `None` for a task every employee has.
    permission: Option<&'static str>,
    /// Counts the open items; the caller's id is bound to each `?`.
    count: &'static str,
}

// An alert belongs to the caller when it names them, or when it names no
// user and goes to the caller's department, as in the bell.
const TASKS: &[Task] = &[
    Task {
        task: "unread_alerts",
        permission: None,
        count: "SELECT COUNT(*) FROM {prefix}alert AS a
                WHERE a.is_read = 0 AND (a.user_id = ? OR (a.user_id IS NULL AND a.department_id = (
                    SELECT department_id FROM {prefix}app_user WHERE id = ?)))",
    },
    Task {
        task: "collaborator_applications",
        permission: Some("logistics.collaborators.approve"),
        count: "SELECT COUNT(*) FROM {prefix}logistics_application WHERE status = 'pending'",
    },
    Task {
        task: "agreements_negotiating",
        permission: Some("marketplace.agreements.manage"),
        count: "SELECT COUNT(*) FROM {prefix}sales_agreement WHERE status = 'negotiating'",
    },
    // The same sales as GET /seller-payouts/pending: one per seller owed.
    Task {
        task: "seller_payouts",
        permission: Some("payouts.manage"),
        count: "SELECT COUNT(DISTINCT l.collaborator_id)
                FROM {prefix}v_order_line l
                JOIN {prefix}customer_order o ON o.id = l.order_id
                WHERE l.payout_id IS NULL AND o.status = 'delivered'",
    },
];

async fn today(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Dashboard>, AppError> {
    let database = &state.database;
    let date = domain::time::madrid_date(&Utc::now());
    let (start, end) = day_bounds(date)?;

    let mut unavailable = Vec::new();

    let shipments = if caller.allows(database, "shipments.manage").await? {
        let summary = shipment_summary(database, start, end).await;
        part(summary, "shipments", &mut unavailable)
    } else {
        None
    };

    let invoices = if caller.allows(database, "billing.issue").await? {
        let summary = invoice_summary(database, date).await;
        part(summary, "invoices", &mut unavailable)
    } else {
        None
    };

    let mut pending = Vec::new();
    for task in TASKS {
        if let Some(code) = task.permission
            && !caller.allows(database, code).await?
        {
            continue;
        }
        match count(database, task.count, caller.user_id).await {
            Ok(count) => pending.push(PendingTask {
                task: task.task,
                count,
            }),
            Err(error) => {
                eprintln!("dashboard task {} failed: {error}", task.task);
                unavailable.push(task.task);
            }
        }
    }

    Ok(Json(Dashboard {
        date: date.to_string(),
        shipments,
        invoices,
        pending,
        unavailable,
    }))
}

/// Keeps a summary that worked; one that failed is logged with its real
/// cause and reported by name, so the page can say what is missing.
fn part<T>(
    result: Result<T, sqlx::Error>,
    name: &'static str,
    unavailable: &mut Vec<&'static str>,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("dashboard part {name} failed: {error}");
            unavailable.push(name);
            None
        }
    }
}

async fn shipment_summary(
    database: &MySqlPool,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<ShipmentSummary, sqlx::Error> {
    Ok(ShipmentSummary {
        registered: reached(database, "registered", start, end).await?,
        delivered: reached(database, "delivered", start, end).await?,
        incidents: reached(database, "incident", start, end).await?,
    })
}

async fn invoice_summary(
    database: &MySqlPool,
    date: NaiveDate,
) -> Result<InvoiceSummary, sqlx::Error> {
    let (issued, issued_cents): (i64, i64) = sqlx::query_as(&sql(
        "SELECT COUNT(*), CAST(COALESCE(SUM(total_cents), 0) AS SIGNED)
         FROM {prefix}invoice WHERE issue_date = ? AND voided = 0",
    ))
    .bind(date.to_string())
    .fetch_one(database)
    .await?;
    let overdue = count(
        database,
        "SELECT COUNT(*) FROM {prefix}v_invoice WHERE status = 'overdue'",
        0,
    )
    .await?;
    Ok(InvoiceSummary {
        issued,
        issued_cents,
        overdue,
    })
}

/// The UTC instants a Madrid day starts and ends at: the database keeps UTC.
fn day_bounds(date: NaiveDate) -> Result<(DateTime<Utc>, DateTime<Utc>), AppError> {
    let midnight = |day: NaiveDate| domain::time::madrid_to_utc(day, NaiveTime::MIN);
    date.checked_add_days(Days::new(1))
        .and_then(|next| Some((midnight(date)?, midnight(next)?)))
        .ok_or_else(|| AppError::Internal("Unreadable dashboard day".into()))
}

/// Shipments with a change to `status` in `[start, end)`. A shipment that
/// went through it twice counts once.
async fn reached(
    database: &MySqlPool,
    status: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(&sql(
        "SELECT COUNT(DISTINCT shipment_id) FROM {prefix}shipment_status_history
         WHERE status = ? AND changed_at >= ? AND changed_at < ?",
    ))
    .bind(status)
    .bind(stored(start))
    .bind(stored(end))
    .fetch_one(database)
    .await
}

/// How the database's `DATETIME` columns spell an instant.
fn stored(instant: DateTime<Utc>) -> String {
    instant.format("%Y-%m-%d %H:%M:%S").to_string()
}

async fn count(database: &MySqlPool, query: &str, user_id: i32) -> Result<i64, sqlx::Error> {
    let query = sql(query);
    let mut statement = sqlx::query_scalar(&query);
    for _ in 0..query.matches('?').count() {
        statement = statement.bind(user_id);
    }
    statement.fetch_one(database).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_winter_day_starts_an_hour_before_utc_midnight() {
        let (start, end) = day_bounds(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()).unwrap();
        assert_eq!(start.to_rfc3339(), "2026-12-16T23:00:00+00:00");
        assert_eq!(end.to_rfc3339(), "2026-12-17T23:00:00+00:00");
    }

    #[test]
    fn the_day_the_clocks_go_forward_lasts_23_hours() {
        let (start, end) = day_bounds(NaiveDate::from_ymd_opt(2026, 3, 29).unwrap()).unwrap();
        assert_eq!(start.to_rfc3339(), "2026-03-28T23:00:00+00:00");
        assert_eq!((end - start).num_hours(), 23);
    }

    #[test]
    fn every_task_counts_with_the_prefix() {
        for task in TASKS {
            assert!(task.count.contains("{prefix}"), "{}", task.task);
        }
    }
}
