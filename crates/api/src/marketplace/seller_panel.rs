//! The seller's own sales, payouts and agreement (SEL-02): read-only views of
//! what administration records in `order_line`, `seller_payout` and
//! `sales_agreement` (specification, "Seller panel API").
//!
//! The seller is always the caller's own collaborator, never one the client
//! names. The amounts follow `v_seller_payout`, like the administration's
//! payouts, so both sides show the same figures.

use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::get,
};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, mysql::MySqlRow};

use super::{
    payouts::{SUMS, Totals, line_commission, totals},
    seller_products::SellerAccess,
};
use crate::{AppState, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/seller/sales", get(sales))
        .route("/api/v1/seller/payouts", get(payouts))
        .route("/api/v1/seller/agreement", get(agreement))
}

const DEFAULT_LIMIT: u16 = 50;
const MAX_LIMIT: u16 = 100;

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Seller panel database operation failed".into())
}

fn limit(value: Option<u16>) -> Result<u16, AppError> {
    let limit = value.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(AppError::InvalidRequest(format!(
            "The limit is from 1 to {MAX_LIMIT}"
        )));
    }
    Ok(limit)
}

// ---------------------------------------------------------------- sales

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaleFilters {
    /// `YYYY-MM-DD` order dates; `from` is included and `before` is not.
    from: Option<String>,
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

fn day(value: Option<&str>) -> Result<Option<NaiveDate>, AppError> {
    value
        .map(|value| {
            NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map_err(|_| invalid("Sale dates are YYYY-MM-DD"))
        })
        .transpose()
}

#[derive(Serialize)]
struct Sale {
    line_id: i32,
    order_number: String,
    /// `YYYY-MM-DD`.
    order_date: String,
    /// The order's status: the seller is owed the sale once it is `delivered`.
    order_status: String,
    reference: String,
    product_name: String,
    quantity: i64,
    unit_price_cents: i64,
    sales_cents: i64,
    commission_pct: f64,
    commission_cents: i64,
    amount_cents: i64,
    /// The payout that paid this sale, if any.
    payout_id: Option<i32>,
}

fn sale(row: &MySqlRow) -> Result<Sale, sqlx::Error> {
    let quantity: i64 = row.try_get("quantity")?;
    let unit_price_cents: i64 = row.try_get("unit_price_cents")?;
    let commission_pct: f64 = row.try_get("commission_pct")?;
    let sales_cents = quantity * unit_price_cents;
    // The percentage has two decimals, so its hundredths are exact.
    let commission_cents = line_commission(sales_cents, (commission_pct * 100.0).round() as i64);
    Ok(Sale {
        line_id: row.try_get("id")?,
        order_number: row.try_get("number")?,
        order_date: row.try_get("order_date")?,
        order_status: row.try_get("status")?,
        reference: row.try_get("reference")?,
        product_name: row.try_get("name")?,
        quantity,
        unit_price_cents,
        sales_cents,
        commission_pct,
        commission_cents,
        amount_cents: sales_cents - commission_cents,
        payout_id: row.try_get("payout_id")?,
    })
}

/// The seller's sale lines, newest order first.
async fn sales(
    State(state): State<AppState>,
    seller: SellerAccess,
    query: Result<Query<SaleFilters>, QueryRejection>,
) -> Result<Json<Vec<Sale>>, AppError> {
    let Query(filters) = query?;
    let from = day(filters.from.as_deref())?;
    let before = day(filters.before.as_deref())?;
    if matches!((from, before), (Some(from), Some(before)) if from >= before) {
        return Err(invalid("The start of the dates must be before their end"));
    }
    let (from, before) = (from.map(|d| d.to_string()), before.map(|d| d.to_string()));
    let rows = sqlx::query(&sql(
        "SELECT l.id, o.number, CAST(o.order_date AS CHAR) AS order_date, o.status,
            p.reference, p.name, CAST(l.quantity AS SIGNED) AS quantity,
            CAST(l.unit_price_cents AS SIGNED) AS unit_price_cents,
            CAST(l.commission_pct AS DOUBLE) AS commission_pct, l.payout_id
         FROM {prefix}v_order_line l
         JOIN {prefix}customer_order o ON o.id = l.order_id
         JOIN {prefix}product p ON p.id = l.product_id
         WHERE l.collaborator_id = ? AND (? IS NULL OR o.order_date >= ?)
           AND (? IS NULL OR o.order_date < ?)
         ORDER BY o.order_date DESC, l.id DESC LIMIT ? OFFSET ?",
    ))
    .bind(seller.collaborator_id)
    .bind(&from)
    .bind(&from)
    .bind(&before)
    .bind(&before)
    .bind(u32::from(limit(filters.limit)?))
    .bind(filters.offset.unwrap_or(0))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(sale)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(Json(rows))
}

// -------------------------------------------------------------- payouts

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PayoutFilters {
    /// ISO 8601 with an offset, as in `GET /seller-payouts`.
    from: Option<String>,
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

/// `paid_at` is a UTC `DATETIME`, so the bounds are compared as UTC text.
fn instant(value: Option<&str>) -> Result<Option<String>, AppError> {
    value
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|date| date.with_timezone(&Utc))
                .map_err(|_| invalid("Payout dates must be ISO 8601 with an offset"))
        })
        .transpose()
        .map(|date| date.map(|date| date.format("%Y-%m-%d %H:%M:%S").to_string()))
}

#[derive(Serialize)]
struct Pending {
    #[serde(flatten)]
    totals: Totals,
    first_sale_date: Option<String>,
    last_sale_date: Option<String>,
    /// From the seller's latest agreed agreement.
    payout_day: Option<i64>,
    /// The next day on or after today (Madrid) that is the payout day.
    next_payout_date: Option<String>,
}

#[derive(Serialize)]
struct Payout {
    id: i32,
    #[serde(with = "domain::time::madrid")]
    paid_at: DateTime<Utc>,
    transfer_reference: String,
    #[serde(flatten)]
    totals: Totals,
    first_sale_date: Option<String>,
    last_sale_date: Option<String>,
}

#[derive(Serialize)]
struct Payouts {
    /// Delivered sales not paid yet.
    pending: Pending,
    /// Payouts already made, newest first.
    payouts: Vec<Payout>,
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|first| first.pred_opt())
        .map_or(28, |last| last.day())
}

/// The first date on or after `today` whose day is the payout day, which
/// falls on the last day of a month that is shorter.
fn next_payout_date(today: NaiveDate, payout_day: u32) -> Option<NaiveDate> {
    let in_month = |year, month| {
        NaiveDate::from_ymd_opt(year, month, payout_day.min(last_day_of_month(year, month)))
    };
    let this_month = in_month(today.year(), today.month())?;
    if this_month >= today {
        return Some(this_month);
    }
    if today.month() == 12 {
        in_month(today.year() + 1, 1)
    } else {
        in_month(today.year(), today.month() + 1)
    }
}

fn payout(row: &MySqlRow) -> Result<Payout, sqlx::Error> {
    let paid_at: String = row.try_get("paid_at")?;
    let paid_at = NaiveDateTime::parse_from_str(&paid_at, "%Y-%m-%d %H:%M:%S")
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?
        .and_utc();
    Ok(Payout {
        id: row.try_get("id")?,
        paid_at,
        transfer_reference: row.try_get("transfer_reference")?,
        totals: totals(row)?,
        first_sale_date: row.try_get("first_sale_date")?,
        last_sale_date: row.try_get("last_sale_date")?,
    })
}

/// What the seller is owed and the payouts made to it.
async fn payouts(
    State(state): State<AppState>,
    seller: SellerAccess,
    query: Result<Query<PayoutFilters>, QueryRejection>,
) -> Result<Json<Payouts>, AppError> {
    let Query(filters) = query?;
    let from = instant(filters.from.as_deref())?;
    let before = instant(filters.before.as_deref())?;
    if matches!((&from, &before), (Some(from), Some(before)) if from >= before) {
        return Err(invalid("The start of the dates must be before their end"));
    }
    let limit = limit(filters.limit)?;

    let pending = sqlx::query(&sql(&format!(
        "SELECT {SUMS},
            (SELECT CAST(a.payout_day AS SIGNED) FROM {{prefix}}v_sales_agreement a
             WHERE a.collaborator_id = ? AND a.accepted_sequence IS NOT NULL
             ORDER BY a.id DESC LIMIT 1) AS payout_day
         FROM {{prefix}}v_order_line l
         JOIN {{prefix}}customer_order o ON o.id = l.order_id
         WHERE l.collaborator_id = ? AND l.payout_id IS NULL AND o.status = 'delivered'"
    )))
    .bind(seller.collaborator_id)
    .bind(seller.collaborator_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    let payout_day: Option<i64> = pending.try_get("payout_day").map_err(database_error)?;
    let today = domain::time::madrid_date(&Utc::now());
    let pending = Pending {
        totals: totals(&pending).map_err(database_error)?,
        first_sale_date: pending.try_get("first_sale_date").map_err(database_error)?,
        last_sale_date: pending.try_get("last_sale_date").map_err(database_error)?,
        payout_day,
        next_payout_date: payout_day
            .and_then(|day| u32::try_from(day).ok())
            .and_then(|day| next_payout_date(today, day))
            .map(|date| date.to_string()),
    };

    let rows = sqlx::query(&sql(&format!(
        "SELECT p.id, DATE_FORMAT(p.paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at,
            p.transfer_reference, {SUMS}
         FROM {{prefix}}seller_payout p
         LEFT JOIN {{prefix}}v_order_line l ON l.payout_id = p.id
         LEFT JOIN {{prefix}}customer_order o ON o.id = l.order_id
         WHERE p.collaborator_id = ? AND p.paid_at IS NOT NULL
           AND (? IS NULL OR p.paid_at >= ?) AND (? IS NULL OR p.paid_at < ?)
         GROUP BY p.id, p.paid_at, p.transfer_reference
         ORDER BY p.paid_at DESC, p.id DESC LIMIT ? OFFSET ?"
    )))
    .bind(seller.collaborator_id)
    .bind(&from)
    .bind(&from)
    .bind(&before)
    .bind(&before)
    .bind(u32::from(limit))
    .bind(filters.offset.unwrap_or(0))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(payout)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(Json(Payouts {
        pending,
        payouts: rows,
    }))
}

// ------------------------------------------------------------ agreement

#[derive(Serialize)]
struct Step {
    sequence: i64,
    proposed_by: String,
    commission_pct: f64,
    payout_day: i64,
    start_date: String,
    comment: Option<String>,
}

#[derive(Serialize)]
struct Agreement {
    id: i32,
    /// `negotiating`, `agreed`, `rejected`, `suspended` or `terminated`.
    status: String,
    /// Whether it lets the seller sell today (`v_sales_agreement.in_force`).
    in_force: bool,
    /// The terms of the accepted proposal, or of the last one while negotiating.
    commission_pct: Option<f64>,
    payout_day: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    status_reason: Option<String>,
    /// The signed contract in Documents, once agreed.
    contract_document_id: Option<i32>,
    steps: Vec<Step>,
}

/// The agreement that matters now: the one agreed or suspended, else the one
/// in negotiation, else the latest that ended. 404 if the seller never had one.
async fn agreement(
    State(state): State<AppState>,
    seller: SellerAccess,
) -> Result<Json<Agreement>, AppError> {
    let row = sqlx::query(&sql(
        "SELECT id, status, CAST(COALESCE(in_force, 0) AS SIGNED) AS in_force,
            CAST(commission_pct AS DOUBLE) AS commission_pct,
            CAST(payout_day AS SIGNED) AS payout_day,
            CAST(start_date AS CHAR) AS start_date, CAST(end_date AS CHAR) AS end_date,
            status_reason, contract_document_id
         FROM {prefix}v_sales_agreement WHERE collaborator_id = ?
         ORDER BY current_key IS NULL, current_key DESC, id DESC LIMIT 1",
    ))
    .bind(seller.collaborator_id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Agreement"))?;
    let id: i32 = row.try_get("id").map_err(database_error)?;
    let steps = sqlx::query(&sql(
        "SELECT CAST(sequence AS SIGNED) AS sequence, proposed_by,
            CAST(commission_pct AS DOUBLE) AS commission_pct,
            CAST(payout_day AS SIGNED) AS payout_day,
            CAST(start_date AS CHAR) AS start_date, comment
         FROM {prefix}sales_negotiation_step WHERE agreement_id = ? ORDER BY sequence",
    ))
    .bind(id)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(|step| {
        Ok(Step {
            sequence: step.try_get("sequence")?,
            proposed_by: step.try_get("proposed_by")?,
            commission_pct: step.try_get("commission_pct")?,
            payout_day: step.try_get("payout_day")?,
            start_date: step.try_get("start_date")?,
            comment: step.try_get("comment")?,
        })
    })
    .collect::<Result<Vec<_>, sqlx::Error>>()
    .map_err(database_error)?;
    let in_force: i64 = row.try_get("in_force").map_err(database_error)?;
    Ok(Json(Agreement {
        id,
        status: row.try_get("status").map_err(database_error)?,
        in_force: in_force != 0,
        commission_pct: row.try_get("commission_pct").map_err(database_error)?,
        payout_day: row.try_get("payout_day").map_err(database_error)?,
        start_date: row.try_get("start_date").map_err(database_error)?,
        end_date: row.try_get("end_date").map_err(database_error)?,
        status_reason: row.try_get("status_reason").map_err(database_error)?,
        contract_document_id: row
            .try_get("contract_document_id")
            .map_err(database_error)?,
        steps,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn the_next_payout_is_this_month_or_the_next() {
        assert_eq!(
            next_payout_date(date(2026, 12, 17), 20),
            Some(date(2026, 12, 20))
        );
        assert_eq!(
            next_payout_date(date(2026, 12, 20), 20),
            Some(date(2026, 12, 20))
        );
        assert_eq!(
            next_payout_date(date(2026, 12, 21), 20),
            Some(date(2027, 1, 20))
        );
    }

    #[test]
    fn a_short_month_pays_on_its_last_day() {
        assert_eq!(
            next_payout_date(date(2027, 2, 10), 31),
            Some(date(2027, 2, 28))
        );
        assert_eq!(
            next_payout_date(date(2027, 2, 28), 30),
            Some(date(2027, 2, 28))
        );
        assert_eq!(
            next_payout_date(date(2027, 1, 31), 31),
            Some(date(2027, 1, 31))
        );
        assert_eq!(next_payout_date(date(2027, 2, 1), 0), None);
    }
}
