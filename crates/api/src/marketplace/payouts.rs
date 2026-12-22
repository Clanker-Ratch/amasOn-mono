//! Seller payouts (PAG-04): what administration owes each seller and the
//! payouts already made.
//!
//! A sale is owed to its seller once its order is delivered, and it is paid
//! only once: marking a payout as paid creates a `seller_payout` row and links
//! every pending line of that seller to it. The amounts follow
//! `v_seller_payout`: the sale is the price without VAT, and the commission of
//! the line's agreement is rounded per line.

use axum::{
    Json, Router,
    extract::{
        Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{MySql, Row, Transaction, mysql::MySqlRow};

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

struct ManagePayouts;

impl RoutePermission for ManagePayouts {
    const CODE: &'static str = "payouts.manage";
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/seller-payouts", get(history).post(mark_paid))
        .route("/api/v1/seller-payouts/pending", get(pending))
}

/// The column is `VARCHAR(40)` with a unique key.
const REFERENCE_MAX: usize = 40;
const DEFAULT_LIMIT: u16 = 50;
const MAX_LIMIT: u16 = 100;

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Seller payout database operation failed".into())
}

/// The commission of one line, in cents. `commission_bp` is the agreement's
/// percentage times 100, exact because the column is `DECIMAL(5,2)`. It rounds
/// half up, as `ROUND` does in `v_seller_payout` for these positive amounts.
pub(super) fn line_commission(sales_cents: i64, commission_bp: i64) -> i64 {
    (sales_cents * commission_bp + 5_000) / 10_000
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Totals {
    pub(super) sales_count: i64,
    pub(super) sales_cents: i64,
    pub(super) commission_cents: i64,
    pub(super) amount_cents: i64,
}

impl Totals {
    fn add(&mut self, quantity: i64, unit_price_cents: i64, commission_bp: i64) {
        let sales = quantity * unit_price_cents;
        let commission = line_commission(sales, commission_bp);
        self.sales_count += 1;
        self.sales_cents += sales;
        self.commission_cents += commission;
        self.amount_cents += sales - commission;
    }
}

/// The sums of a group of lines, with the same formulas as `v_seller_payout`.
/// `l` is `v_order_line` and `o` its `customer_order`.
pub(super) const SUMS: &str = "COUNT(l.id) AS sales_count,
    CAST(COALESCE(SUM(l.quantity * l.unit_price_cents), 0) AS SIGNED) AS sales_cents,
    CAST(COALESCE(SUM(ROUND(l.quantity * l.unit_price_cents * l.commission_pct / 100, 0)), 0) AS SIGNED) AS commission_cents,
    CAST(COALESCE(SUM(l.quantity * l.unit_price_cents
        - ROUND(l.quantity * l.unit_price_cents * l.commission_pct / 100, 0)), 0) AS SIGNED) AS amount_cents,
    CAST(MIN(o.order_date) AS CHAR) AS first_sale_date,
    CAST(MAX(o.order_date) AS CHAR) AS last_sale_date";

pub(super) fn totals(row: &MySqlRow) -> Result<Totals, sqlx::Error> {
    Ok(Totals {
        sales_count: row.try_get("sales_count")?,
        sales_cents: row.try_get("sales_cents")?,
        commission_cents: row.try_get("commission_cents")?,
        amount_cents: row.try_get("amount_cents")?,
    })
}

#[derive(Serialize)]
struct Pending {
    collaborator_id: i32,
    legal_name: String,
    trade_name: Option<String>,
    tax_id: Option<String>,
    /// Only the end of the IBAN: enough to check the transfer.
    iban_last4: Option<String>,
    /// From the seller's latest agreed agreement, if it ever had one.
    payout_day: Option<i64>,
    #[serde(flatten)]
    totals: Totals,
    /// `YYYY-MM-DD` order dates of the oldest and newest pending sale.
    first_sale_date: Option<String>,
    last_sale_date: Option<String>,
}

/// One row per seller with delivered sales not paid yet.
async fn pending(
    State(state): State<AppState>,
    _access: RequirePermission<ManagePayouts>,
) -> Result<Json<Vec<Pending>>, AppError> {
    let rows = sqlx::query(&sql(&format!(
        "SELECT c.id AS collaborator_id, c.legal_name, c.trade_name, c.tax_id,
            RIGHT(c.iban, 4) AS iban_last4,
            (SELECT CAST(a.payout_day AS SIGNED) FROM {{prefix}}v_sales_agreement a
             WHERE a.collaborator_id = c.id AND a.accepted_sequence IS NOT NULL
             ORDER BY a.id DESC LIMIT 1) AS payout_day,
            {SUMS}
         FROM {{prefix}}v_order_line l
         JOIN {{prefix}}customer_order o ON o.id = l.order_id
         JOIN {{prefix}}collaborator c ON c.id = l.collaborator_id
         WHERE l.payout_id IS NULL AND o.status = 'delivered'
         GROUP BY c.id, c.legal_name, c.trade_name, c.tax_id, c.iban
         ORDER BY c.legal_name, c.id"
    )))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(|row| {
        Ok(Pending {
            collaborator_id: row.try_get("collaborator_id")?,
            legal_name: row.try_get("legal_name")?,
            trade_name: row.try_get("trade_name")?,
            tax_id: row.try_get("tax_id")?,
            iban_last4: row.try_get("iban_last4")?,
            payout_day: row.try_get("payout_day")?,
            totals: totals(row)?,
            first_sale_date: row.try_get("first_sale_date")?,
            last_sale_date: row.try_get("last_sale_date")?,
        })
    })
    .collect::<Result<Vec<_>, sqlx::Error>>()
    .map_err(database_error)?;
    Ok(Json(rows))
}

#[derive(Serialize)]
struct Payout {
    id: i32,
    collaborator_id: i32,
    legal_name: String,
    trade_name: Option<String>,
    tax_id: Option<String>,
    #[serde(with = "domain::time::madrid")]
    paid_at: DateTime<Utc>,
    transfer_reference: String,
    recorded_by_email: Option<String>,
    #[serde(flatten)]
    totals: Totals,
    first_sale_date: Option<String>,
    last_sale_date: Option<String>,
}

const PAYOUT_QUERY: &str = "SELECT p.id, p.collaborator_id, c.legal_name, c.trade_name, c.tax_id,
        DATE_FORMAT(p.paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at, p.transfer_reference,
        u.email AS recorded_by_email, {SUMS}
     FROM {prefix}seller_payout p
     JOIN {prefix}collaborator c ON c.id = p.collaborator_id
     LEFT JOIN {prefix}app_user u ON u.id = p.recorded_by
     LEFT JOIN {prefix}v_order_line l ON l.payout_id = p.id
     LEFT JOIN {prefix}customer_order o ON o.id = l.order_id";

const PAYOUT_GROUP: &str = "GROUP BY p.id, p.collaborator_id, c.legal_name, c.trade_name, c.tax_id,
        p.paid_at, p.transfer_reference, u.email";

fn payout_query(tail: &str) -> String {
    sql(&format!("{} {tail}", PAYOUT_QUERY.replace("{SUMS}", SUMS)))
}

fn payout(row: &MySqlRow) -> Result<Payout, sqlx::Error> {
    let paid_at: String = row.try_get("paid_at")?;
    let paid_at = NaiveDateTime::parse_from_str(&paid_at, "%Y-%m-%d %H:%M:%S")
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?
        .and_utc();
    Ok(Payout {
        id: row.try_get("id")?,
        collaborator_id: row.try_get("collaborator_id")?,
        legal_name: row.try_get("legal_name")?,
        trade_name: row.try_get("trade_name")?,
        tax_id: row.try_get("tax_id")?,
        paid_at,
        transfer_reference: row.try_get("transfer_reference")?,
        recorded_by_email: row.try_get("recorded_by_email")?,
        totals: totals(row)?,
        first_sale_date: row.try_get("first_sale_date")?,
        last_sale_date: row.try_get("last_sale_date")?,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    collaborator: Option<i32>,
    /// ISO 8601 with an offset; `from` is included and `before` is not.
    from: Option<String>,
    before: Option<String>,
    limit: Option<u16>,
    offset: Option<u32>,
}

struct Criteria {
    collaborator: Option<i32>,
    from: Option<String>,
    before: Option<String>,
    limit: u16,
    offset: u32,
}

/// `paid_at` is a UTC `DATETIME`, so the bounds are compared as UTC text.
fn instant(value: Option<&str>) -> Result<Option<DateTime<Utc>>, AppError> {
    value
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|date| date.with_timezone(&Utc))
                .map_err(|_| invalid("Payout dates must be ISO 8601 with an offset"))
        })
        .transpose()
}

impl Filters {
    fn validate(self) -> Result<Criteria, AppError> {
        if self.collaborator.is_some_and(|id| id <= 0) {
            return Err(invalid("Unknown seller"));
        }
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        if limit == 0 || limit > MAX_LIMIT {
            return Err(AppError::InvalidRequest(format!(
                "The limit is from 1 to {MAX_LIMIT}"
            )));
        }
        let from = instant(self.from.as_deref())?;
        let before = instant(self.before.as_deref())?;
        if matches!((&from, &before), (Some(from), Some(before)) if from >= before) {
            return Err(invalid("The start of the dates must be before their end"));
        }
        let text = |value: DateTime<Utc>| value.format("%Y-%m-%d %H:%M:%S").to_string();
        Ok(Criteria {
            collaborator: self.collaborator,
            from: from.map(text),
            before: before.map(text),
            limit,
            offset: self.offset.unwrap_or(0),
        })
    }
}

/// Payouts already made, newest first.
async fn history(
    State(state): State<AppState>,
    _access: RequirePermission<ManagePayouts>,
    query: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<Payout>>, AppError> {
    let Query(filters) = query?;
    let criteria = filters.validate()?;
    let rows = sqlx::query(&payout_query(&format!(
        "WHERE p.paid_at IS NOT NULL AND (? IS NULL OR p.collaborator_id = ?)
           AND (? IS NULL OR p.paid_at >= ?) AND (? IS NULL OR p.paid_at < ?)
         {PAYOUT_GROUP}
         ORDER BY p.paid_at DESC, p.id DESC LIMIT ? OFFSET ?"
    )))
    .bind(criteria.collaborator)
    .bind(criteria.collaborator)
    .bind(&criteria.from)
    .bind(&criteria.from)
    .bind(&criteria.before)
    .bind(&criteria.before)
    .bind(u32::from(criteria.limit))
    .bind(criteria.offset)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(payout)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkPaid {
    collaborator_id: i32,
    /// The reference of the bank transfer, required by `seller_payout`.
    transfer_reference: String,
    /// The amount the screen showed: if the pending sales changed since, the
    /// API refuses instead of paying something nobody saw.
    amount_cents: i64,
}

impl MarkPaid {
    fn reference(&self) -> Result<String, AppError> {
        let reference = self.transfer_reference.trim();
        if reference.is_empty() {
            return Err(invalid("The transfer reference is required"));
        }
        if reference.chars().count() > REFERENCE_MAX {
            return Err(AppError::InvalidRequest(format!(
                "The transfer reference is at most {REFERENCE_MAX} characters"
            )));
        }
        Ok(reference.to_owned())
    }
}

fn conflict(code: &'static str, message: &'static str) -> AppError {
    AppError::Conflict { code, message }
}

/// Records that every pending sale of a seller was paid with one transfer.
async fn mark_paid(
    State(state): State<AppState>,
    access: RequirePermission<ManagePayouts>,
    body: Result<Json<MarkPaid>, JsonRejection>,
) -> Result<(StatusCode, Json<Payout>), AppError> {
    let Json(input) = body?;
    let reference = input.reference()?;
    if input.amount_cents < 0 {
        return Err(invalid("The amount cannot be negative"));
    }
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let seller_exists: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}collaborator WHERE id = ?)",
    ))
    .bind(input.collaborator_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if !seller_exists {
        return Err(AppError::NotFound("Collaborator"));
    }
    let (line_ids, totals) = lock_pending(&mut tx, input.collaborator_id).await?;
    if line_ids.is_empty() {
        return Err(conflict(
            "PAYOUT_NOTHING_PENDING",
            "This seller has no delivered sales waiting to be paid",
        ));
    }
    if totals.amount_cents != input.amount_cents {
        return Err(conflict(
            "PAYOUT_AMOUNT_CHANGED",
            "The pending amount of this seller changed: reload it before paying",
        ));
    }
    let id = sqlx::query(&sql(
        "INSERT INTO {prefix}seller_payout (collaborator_id, paid_at, transfer_reference, recorded_by)
         VALUES (?, UTC_TIMESTAMP(), ?, ?)",
    ))
    .bind(input.collaborator_id)
    .bind(&reference)
    .bind(user)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        if error
            .as_database_error()
            .is_some_and(|error| error.is_unique_violation())
        {
            conflict(
                "PAYOUT_REFERENCE_TAKEN",
                "Another payout already has this transfer reference",
            )
        } else {
            database_error(error)
        }
    })?
    .last_insert_id() as i32;
    let mut link =
        sqlx::QueryBuilder::<MySql>::new(sql("UPDATE {prefix}order_line SET payout_id = "));
    link.push_bind(id).push(" WHERE id IN (");
    let mut ids = link.separated(", ");
    for line in &line_ids {
        ids.push_bind(*line);
    }
    link.push(")");
    link.build()
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    audit::record(
        &mut tx,
        user,
        "create",
        "seller_payout",
        id,
        None,
        Some(json!({
            "collaborator_id": input.collaborator_id,
            "transfer_reference": reference,
            "order_line_ids": line_ids,
            "sales_cents": totals.sales_cents,
            "commission_cents": totals.commission_cents,
            "amount_cents": totals.amount_cents,
        })),
    )
    .await?;
    let row = sqlx::query(&payout_query(&format!("WHERE p.id = ? {PAYOUT_GROUP}")))
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    let payout = payout(&row).map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(payout)))
}

/// Locks the seller's delivered, unpaid lines, so two people cannot pay the
/// same sale, and adds them up here rather than through the view, which
/// would not see the same locked rows.
async fn lock_pending(
    tx: &mut Transaction<'_, MySql>,
    collaborator_id: i32,
) -> Result<(Vec<i32>, Totals), AppError> {
    let rows: Vec<(i32, i32, i32, i64)> = sqlx::query_as(&sql(
        "SELECT l.id, l.quantity, l.unit_price_cents, CAST(s.commission_pct * 100 AS SIGNED)
         FROM {prefix}order_line l
         JOIN {prefix}customer_order o ON o.id = l.order_id
         JOIN {prefix}sales_agreement a ON a.id = l.agreement_id
         JOIN {prefix}sales_negotiation_step s
           ON s.agreement_id = a.id AND s.sequence = a.accepted_sequence
         WHERE a.collaborator_id = ? AND l.payout_id IS NULL AND o.status = 'delivered'
         ORDER BY l.id
         FOR UPDATE",
    ))
    .bind(collaborator_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?;
    let mut totals = Totals::default();
    let ids = rows
        .into_iter()
        .map(|(id, quantity, price, commission_bp)| {
            totals.add(i64::from(quantity), i64::from(price), commission_bp);
            id
        })
        .collect();
    Ok((ids, totals))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filters(from: Option<&str>, before: Option<&str>, limit: Option<u16>) -> Filters {
        Filters {
            collaborator: None,
            from: from.map(Into::into),
            before: before.map(Into::into),
            limit,
            offset: None,
        }
    }

    fn mark(reference: &str) -> MarkPaid {
        MarkPaid {
            collaborator_id: 1,
            transfer_reference: reference.into(),
            amount_cents: 100,
        }
    }

    #[test]
    fn commission_rounds_half_up_per_line() {
        // 12.5 % of 1.01 € is 12.625 cents.
        assert_eq!(line_commission(101, 1250), 13);
        assert_eq!(line_commission(100, 1250), 13, "12.5 cents rounds up");
        assert_eq!(line_commission(99, 1250), 12);
        assert_eq!(line_commission(1000, 0), 0);
        assert_eq!(line_commission(1000, 10_000), 1000);
    }

    #[test]
    fn totals_are_the_sale_minus_the_commission() {
        let mut totals = Totals::default();
        totals.add(2, 1000, 1000); // 20.00 € at 10 %
        totals.add(1, 333, 1250); // 3.33 € at 12.5 %: 41.625 cents
        assert_eq!(
            totals,
            Totals {
                sales_count: 2,
                sales_cents: 2333,
                commission_cents: 200 + 42,
                amount_cents: 2333 - 242,
            }
        );
    }

    #[test]
    fn history_filters_are_checked() {
        let criteria = filters(
            Some("2026-12-01T00:00:00+01:00"),
            Some("2026-12-18T00:00:00+01:00"),
            None,
        )
        .validate()
        .unwrap();
        assert_eq!(criteria.from.as_deref(), Some("2026-11-30 23:00:00"));
        assert_eq!(criteria.before.as_deref(), Some("2026-12-17 23:00:00"));
        assert_eq!(criteria.limit, DEFAULT_LIMIT);
        assert_eq!(criteria.offset, 0);

        for bad in [
            filters(Some("2026-12-01"), None, None),
            filters(
                Some("2026-12-18T00:00:00+01:00"),
                Some("2026-12-18T00:00:00+01:00"),
                None,
            ),
            filters(None, None, Some(0)),
            filters(None, None, Some(MAX_LIMIT + 1)),
        ] {
            assert!(bad.validate().is_err());
        }
        let mut negative = filters(None, None, None);
        negative.collaborator = Some(0);
        assert!(negative.validate().is_err());
    }

    #[test]
    fn the_transfer_reference_is_required_trimmed_and_limited() {
        assert_eq!(mark("  TR-2026-001 ").reference().unwrap(), "TR-2026-001");
        assert!(mark("   ").reference().is_err());
        assert!(mark(&"x".repeat(REFERENCE_MAX)).reference().is_ok());
        assert!(mark(&"x".repeat(REFERENCE_MAX + 1)).reference().is_err());
    }

    #[test]
    fn bodies_refuse_unknown_fields() {
        let body = r#"{"collaborator_id":1,"transfer_reference":"A","amount_cents":1,"extra":1}"#;
        assert!(serde_json::from_str::<MarkPaid>(body).is_err());
        assert!(serde_json::from_str::<MarkPaid>(r#"{"collaborator_id":1}"#).is_err());
    }
}
