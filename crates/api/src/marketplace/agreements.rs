//! Sales agreements with sellers and their negotiation (MKT-02).
//!
//! An agreement is a series of proposals that only grows. Accepting one makes
//! the agreement `agreed`; from then on the database decides who can sell
//! (`v_sales_agreement.in_force` and the triggers on `product` and
//! `order_line`), so suspending or terminating an agreement stops the sales of
//! its seller without this module touching any product.

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, post},
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySql, Row, Transaction, mysql::MySqlRow};

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

struct ManageAgreements;

impl RoutePermission for ManageAgreements {
    const CODE: &'static str = "marketplace.agreements.manage";
}

type Tx<'a> = Transaction<'a, MySql>;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/agreements", get(list).post(open))
        .route("/api/v1/agreements/sellers", get(sellers))
        .route("/api/v1/agreements/{id}", get(show))
        .route("/api/v1/agreements/{id}/proposals", post(propose))
        .route("/api/v1/agreements/{id}/agree", post(agree))
        .route("/api/v1/agreements/{id}/reject", post(reject))
        .route("/api/v1/agreements/{id}/suspend", post(suspend))
        .route("/api/v1/agreements/{id}/terminate", post(terminate))
}

const REASON_MAX: usize = 255;
const COMMENT_MAX: usize = 500;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum Proposer {
    Amason,
    Collaborator,
}

impl Proposer {
    fn value(self) -> &'static str {
        match self {
            Self::Amason => "amason",
            Self::Collaborator => "collaborator",
        }
    }
}

/// The terms of one proposal. `start_date` is `YYYY-MM-DD`. The request
/// bodies repeat these fields because serde cannot flatten a struct into one
/// that denies unknown fields.
struct Terms {
    commission_pct: f64,
    payout_day: u8,
    start_date: String,
    comment: Option<String>,
}

struct ValidTerms {
    commission_pct: f64,
    payout_day: u8,
    start_date: NaiveDate,
    comment: Option<String>,
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Agreement database operation failed".into())
}

fn conflict(code: &'static str, message: &'static str) -> AppError {
    AppError::Conflict { code, message }
}

impl Terms {
    fn validate(self) -> Result<ValidTerms, AppError> {
        // The column is DECIMAL(5,2): refuse what it would silently round.
        let cents = self.commission_pct * 100.0;
        if !(0.0..=100.0).contains(&self.commission_pct) || (cents - cents.round()).abs() > 1e-6 {
            return Err(invalid(
                "The commission is a percentage from 0 to 100 with at most two decimals",
            ));
        }
        if !(1..=31).contains(&self.payout_day) {
            return Err(invalid(
                "The payout day is a day of the month, from 1 to 31",
            ));
        }
        let start_date = NaiveDate::parse_from_str(&self.start_date, "%Y-%m-%d")
            .map_err(|_| invalid("The start date must be written as YYYY-MM-DD"))?;
        let comment = clean(self.comment, COMMENT_MAX, "The comment")?;
        Ok(ValidTerms {
            commission_pct: self.commission_pct,
            payout_day: self.payout_day,
            start_date,
            comment,
        })
    }
}

/// Trims optional text; an empty one is the same as none.
fn clean(text: Option<String>, max: usize, name: &str) -> Result<Option<String>, AppError> {
    let Some(text) = text else { return Ok(None) };
    let text = text.trim();
    if text.chars().count() > max {
        return Err(AppError::InvalidRequest(format!(
            "{name} is at most {max} characters"
        )));
    }
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// A reason is mandatory when an agreement is rejected, suspended or ended.
fn reason(text: String) -> Result<String, AppError> {
    clean(Some(text), REASON_MAX, "The reason")?.ok_or_else(|| invalid("A reason is required"))
}

#[derive(Serialize)]
struct AgreementRow {
    id: i32,
    collaborator_id: i32,
    status: String,
    accepted_sequence: Option<i32>,
    end_date: Option<String>,
    contract_document_id: Option<i32>,
    negotiated_by: Option<i32>,
    status_reason: Option<String>,
    terms_sequence: Option<i32>,
    commission_pct: Option<f64>,
    payout_day: Option<i64>,
    start_date: Option<String>,
    in_force: bool,
    row_version: i32,
}

impl AgreementRow {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            collaborator_id: row.try_get("collaborator_id")?,
            status: row.try_get("status")?,
            accepted_sequence: row.try_get("accepted_sequence")?,
            end_date: row.try_get("end_date")?,
            contract_document_id: row.try_get("contract_document_id")?,
            negotiated_by: row.try_get("negotiated_by")?,
            status_reason: row.try_get("status_reason")?,
            terms_sequence: row.try_get("terms_sequence")?,
            commission_pct: row.try_get("commission_pct")?,
            payout_day: row.try_get("payout_day")?,
            start_date: row.try_get("start_date")?,
            in_force: row.try_get("in_force")?,
            row_version: row.try_get("row_version")?,
        })
    }
}

impl StepRow {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            sequence: row.try_get("sequence")?,
            proposed_by: row.try_get("proposed_by")?,
            commission_pct: row.try_get("commission_pct")?,
            payout_day: row.try_get("payout_day")?,
            start_date: row.try_get("start_date")?,
            comment: row.try_get("comment")?,
            recorded_by: row.try_get("recorded_by")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

const AGREEMENT_COLUMNS: &str = "id, collaborator_id, CAST(status AS CHAR) AS status,
    accepted_sequence, CAST(end_date AS CHAR) AS end_date, contract_document_id,
    negotiated_by, status_reason, terms_sequence,
    CAST(commission_pct AS DOUBLE) AS commission_pct, CAST(payout_day AS SIGNED) AS payout_day,
    CAST(start_date AS CHAR) AS start_date, COALESCE(in_force, 0) = 1 AS in_force, row_version";

#[derive(Serialize)]
struct StepRow {
    sequence: i32,
    proposed_by: String,
    commission_pct: f64,
    payout_day: i64,
    start_date: String,
    comment: Option<String>,
    recorded_by: Option<i32>,
    created_at: String,
}

#[derive(Serialize)]
struct AgreementDetail {
    #[serde(flatten)]
    agreement: AgreementRow,
    /// Every proposal, oldest first: the history of the negotiation.
    steps: Vec<StepRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    status: Option<String>,
    collaborator_id: Option<i32>,
}

const STATUSES: [&str; 5] = [
    "negotiating",
    "agreed",
    "rejected",
    "suspended",
    "terminated",
];

async fn list(
    State(state): State<AppState>,
    _access: RequirePermission<ManageAgreements>,
    query: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Vec<AgreementRow>>, AppError> {
    let Query(filters) = query?;
    if filters
        .status
        .as_deref()
        .is_some_and(|status| !STATUSES.contains(&status))
    {
        return Err(invalid("Unknown agreement status"));
    }
    let rows = sqlx::query(&sql(&format!(
        "SELECT {AGREEMENT_COLUMNS} FROM {{prefix}}v_sales_agreement
         WHERE (? IS NULL OR status = ?) AND (? IS NULL OR collaborator_id = ?)
         ORDER BY id DESC"
    )))
    .bind(&filters.status)
    .bind(&filters.status)
    .bind(filters.collaborator_id)
    .bind(filters.collaborator_id)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?
    .iter()
    .map(AgreementRow::from_row)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(Json(rows))
}

/// A collaborator amaSón can open a negotiation with.
#[derive(Serialize)]
struct SellerOption {
    id: i32,
    /// The trade name, or the legal one: what the store shows.
    name: String,
    tax_id: Option<String>,
}

/// Every active collaborator, by name, so that a negotiation is opened by
/// choosing one instead of typing its number.
async fn sellers(
    State(state): State<AppState>,
    _access: RequirePermission<ManageAgreements>,
) -> Result<Json<Vec<SellerOption>>, AppError> {
    let rows: Vec<(i32, String, Option<String>)> = sqlx::query_as(&sql(
        "SELECT id, COALESCE(trade_name, legal_name) AS name, tax_id
         FROM {prefix}collaborator WHERE active = 1 ORDER BY name, id",
    ))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let sellers = rows
        .into_iter()
        .map(|(id, name, tax_id)| SellerOption { id, name, tax_id })
        .collect();
    Ok(Json(sellers))
}

async fn show(
    State(state): State<AppState>,
    _access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<AgreementDetail>, AppError> {
    let Path(id) = path?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let detail = detail(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(detail))
}

async fn detail(tx: &mut Tx<'_>, id: i32) -> Result<AgreementDetail, AppError> {
    let agreement = sqlx::query(&sql(&format!(
        "SELECT {AGREEMENT_COLUMNS} FROM {{prefix}}v_sales_agreement WHERE id = ?"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Agreement"))?;
    let agreement = AgreementRow::from_row(&agreement).map_err(database_error)?;
    let steps = sqlx::query(&sql(
        "SELECT sequence, CAST(proposed_by AS CHAR) AS proposed_by,
                CAST(commission_pct AS DOUBLE) AS commission_pct,
                CAST(payout_day AS SIGNED) AS payout_day, CAST(start_date AS CHAR) AS start_date,
                comment, recorded_by, CAST(created_at AS CHAR) AS created_at
         FROM {prefix}sales_negotiation_step WHERE agreement_id = ? ORDER BY sequence",
    ))
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)?
    .iter()
    .map(StepRow::from_row)
    .collect::<Result<Vec<_>, _>>()
    .map_err(database_error)?;
    Ok(AgreementDetail { agreement, steps })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenAgreement {
    collaborator_id: i32,
    commission_pct: f64,
    payout_day: u8,
    start_date: String,
    comment: Option<String>,
}

/// Starts a negotiation with amaSón's first proposal.
async fn open(
    State(state): State<AppState>,
    access: RequirePermission<ManageAgreements>,
    body: Result<Json<OpenAgreement>, JsonRejection>,
) -> Result<(StatusCode, Json<AgreementDetail>), AppError> {
    let Json(input) = body?;
    let terms = Terms {
        commission_pct: input.commission_pct,
        payout_day: input.payout_day,
        start_date: input.start_date,
        comment: input.comment,
    }
    .validate()?;
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let seller_exists: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}collaborator WHERE id = ? AND active = 1)",
    ))
    .bind(input.collaborator_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if !seller_exists {
        return Err(AppError::NotFound("Collaborator"));
    }
    let id = sqlx::query(&sql(
        "INSERT INTO {prefix}sales_agreement (collaborator_id) VALUES (?)",
    ))
    .bind(input.collaborator_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        // The unique key allows one negotiation per seller at a time.
        if error
            .as_database_error()
            .is_some_and(|error| error.is_unique_violation())
        {
            conflict(
                "AGREEMENT_ALREADY_NEGOTIATING",
                "This seller already has an agreement in negotiation",
            )
        } else {
            database_error(error)
        }
    })?
    .last_insert_id() as i32;
    insert_step(&mut tx, id, 1, Proposer::Amason, &terms, user).await?;
    audit::record(
        &mut tx,
        user,
        "create",
        "sales_agreement",
        id,
        None,
        Some(
            json!({"collaborator_id": input.collaborator_id, "status": "negotiating",
                    "step": step_json(1, Proposer::Amason, &terms)}),
        ),
    )
    .await?;
    let detail = detail(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(detail)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    proposed_by: Proposer,
    commission_pct: f64,
    payout_day: u8,
    start_date: String,
    comment: Option<String>,
}

/// A proposal or counter-proposal, from amaSón or from the seller, which
/// administration records. Each one is a new step: nothing is overwritten.
async fn propose(
    State(state): State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Proposal>, JsonRejection>,
) -> Result<(StatusCode, Json<AgreementDetail>), AppError> {
    let Path(id) = path?;
    let Json(input) = body?;
    let terms = Terms {
        commission_pct: input.commission_pct,
        payout_day: input.payout_day,
        start_date: input.start_date,
        comment: input.comment,
    }
    .validate()?;
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let status = lock_status(&mut tx, id).await?;
    require_status(&status, &["negotiating"])?;
    let sequence = last_sequence(&mut tx, id).await? + 1;
    insert_step(&mut tx, id, sequence, input.proposed_by, &terms, user).await?;
    bump(&mut tx, id).await?;
    audit::record(
        &mut tx,
        user,
        "update",
        "sales_agreement",
        id,
        Some(json!({"status": "negotiating"})),
        Some(json!({"status": "negotiating", "step": step_json(sequence, input.proposed_by, &terms)})),
    )
    .await?;
    let detail = detail(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(detail)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Agree {
    /// The signed contract, already stored as a document.
    /// The signed contract in Documents, when there is one.
    contract_document_id: Option<i32>,
}

/// Accepts the last proposal: its terms become those of the agreement.
async fn agree(
    State(state): State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Agree>, JsonRejection>,
) -> Result<Json<AgreementDetail>, AppError> {
    let Path(id) = path?;
    let Json(input) = body?;
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let status = lock_status(&mut tx, id).await?;
    require_status(&status, &["negotiating"])?;
    if let Some(document) = input.contract_document_id {
        let exists: bool = sqlx::query_scalar(&sql(
            "SELECT EXISTS(SELECT 1 FROM {prefix}document WHERE id = ?)",
        ))
        .bind(document)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        if !exists {
            return Err(invalid("The contract document does not exist"));
        }
    }
    let sequence = last_sequence(&mut tx, id).await?;
    let result = sqlx::query(&sql(
        "UPDATE {prefix}sales_agreement SET status = 'agreed', accepted_sequence = ?,
           contract_document_id = ?, negotiated_by = ?, row_version = row_version + 1
         WHERE id = ?",
    ))
    .bind(sequence)
    .bind(input.contract_document_id)
    .bind(user)
    .bind(id)
    .execute(&mut *tx)
    .await;
    result.map_err(|error| {
        // Only one agreement per seller can be agreed or suspended.
        if error
            .as_database_error()
            .is_some_and(|error| error.is_unique_violation())
        {
            conflict(
                "AGREEMENT_ALREADY_IN_PLACE",
                "This seller already has an agreed or suspended agreement: terminate it first",
            )
        } else {
            database_error(error)
        }
    })?;
    audit::record(
        &mut tx,
        user,
        "update",
        "sales_agreement",
        id,
        Some(json!({"status": "negotiating"})),
        Some(json!({"status": "agreed", "accepted_sequence": sequence,
                    "contract_document_id": input.contract_document_id})),
    )
    .await?;
    let detail = detail(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(detail))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reason {
    reason: String,
}

async fn reject(
    state: State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
) -> Result<Json<AgreementDetail>, AppError> {
    change_status(
        state,
        access,
        path,
        body,
        "rejected",
        &["negotiating"],
        None,
    )
    .await
}

async fn suspend(
    state: State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
) -> Result<Json<AgreementDetail>, AppError> {
    change_status(state, access, path, body, "suspended", &["agreed"], None).await
}

/// Ends the agreement today (UTC, as the database counts it). The seller
/// stops selling at once; sales already made keep the agreement they used.
async fn terminate(
    state: State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
) -> Result<Json<AgreementDetail>, AppError> {
    let today = Utc::now().date_naive();
    change_status(
        state,
        access,
        path,
        body,
        "terminated",
        &["agreed", "suspended"],
        Some(today),
    )
    .await
}

/// A decision that only moves the agreement to another status with a reason.
async fn change_status(
    State(state): State<AppState>,
    access: RequirePermission<ManageAgreements>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<Reason>, JsonRejection>,
    to: &'static str,
    from: &[&str],
    end_date: Option<NaiveDate>,
) -> Result<Json<AgreementDetail>, AppError> {
    let Path(id) = path?;
    let Json(input) = body?;
    let reason = reason(input.reason)?;
    let user = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let before = lock_status(&mut tx, id).await?;
    require_status(&before, from)?;
    sqlx::query(&sql(
        "UPDATE {prefix}sales_agreement SET status = ?, status_reason = ?,
           end_date = COALESCE(?, end_date), row_version = row_version + 1 WHERE id = ?",
    ))
    .bind(to)
    .bind(&reason)
    .bind(end_date.map(|date| date.to_string()))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        user,
        "update",
        "sales_agreement",
        id,
        Some(json!({"status": before})),
        Some(json!({"status": to, "reason": reason, "end_date": end_date.map(|d| d.to_string())})),
    )
    .await?;
    let detail = detail(&mut tx, id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(detail))
}

/// Locks the agreement so two decisions cannot cross, and returns its status.
async fn lock_status(tx: &mut Tx<'_>, id: i32) -> Result<String, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT CAST(status AS CHAR) FROM {prefix}sales_agreement WHERE id = ? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Agreement"))
}

fn require_status(current: &str, allowed: &[&str]) -> Result<(), AppError> {
    if allowed.contains(&current) {
        Ok(())
    } else {
        Err(conflict(
            "AGREEMENT_STATUS",
            "The agreement is not in a status that allows this action",
        ))
    }
}

async fn last_sequence(tx: &mut Tx<'_>, id: i32) -> Result<i32, AppError> {
    let last: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT MAX(sequence) FROM {prefix}sales_negotiation_step WHERE agreement_id = ?",
    ))
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(last.unwrap_or(0))
}

async fn bump(tx: &mut Tx<'_>, id: i32) -> Result<(), AppError> {
    sqlx::query(&sql(
        "UPDATE {prefix}sales_agreement SET row_version = row_version + 1 WHERE id = ?",
    ))
    .bind(id)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(())
}

async fn insert_step(
    tx: &mut Tx<'_>,
    agreement: i32,
    sequence: i32,
    proposer: Proposer,
    terms: &ValidTerms,
    user: i32,
) -> Result<(), AppError> {
    sqlx::query(&sql(
        "INSERT INTO {prefix}sales_negotiation_step
           (agreement_id, sequence, proposed_by, commission_pct, payout_day, start_date, comment, recorded_by)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    ))
    .bind(agreement)
    .bind(sequence)
    .bind(proposer.value())
    .bind(terms.commission_pct)
    .bind(terms.payout_day)
    .bind(terms.start_date.to_string())
    .bind(&terms.comment)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(())
}

fn step_json(sequence: i32, proposer: Proposer, terms: &ValidTerms) -> Value {
    json!({"sequence": sequence, "proposed_by": proposer.value(),
           "commission_pct": terms.commission_pct, "payout_day": terms.payout_day,
           "start_date": terms.start_date.to_string(), "comment": terms.comment})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(commission_pct: f64, payout_day: u8, start_date: &str) -> Terms {
        Terms {
            commission_pct,
            payout_day,
            start_date: start_date.into(),
            comment: None,
        }
    }

    #[test]
    fn accepts_normal_terms() {
        let valid = terms(12.5, 15, "2027-01-01").validate().unwrap();
        assert_eq!(valid.payout_day, 15);
        assert!(terms(0.0, 1, "2027-01-01").validate().is_ok());
        assert!(terms(100.0, 31, "2027-01-01").validate().is_ok());
    }

    #[test]
    fn rejects_bad_commissions_days_and_dates() {
        for bad in [
            terms(-0.01, 10, "2027-01-01"),
            terms(100.01, 10, "2027-01-01"),
            terms(10.005, 10, "2027-01-01"),
            terms(f64::NAN, 10, "2027-01-01"),
            terms(10.0, 0, "2027-01-01"),
            terms(10.0, 32, "2027-01-01"),
            terms(10.0, 10, "01/01/2027"),
            terms(10.0, 10, "2027-02-30"),
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn comments_are_trimmed_and_limited() {
        let mut long = terms(10.0, 10, "2027-01-01");
        long.comment = Some("x".repeat(COMMENT_MAX + 1));
        assert!(long.validate().is_err());
        let mut blank = terms(10.0, 10, "2027-01-01");
        blank.comment = Some("   ".into());
        assert_eq!(blank.validate().unwrap().comment, None);
    }

    #[test]
    fn bodies_refuse_unknown_fields() {
        let body = r#"{"proposed_by":"collaborator","commission_pct":8.5,"payout_day":5,"start_date":"2027-01-01"}"#;
        let proposal: Proposal = serde_json::from_str(body).unwrap();
        assert_eq!(proposal.proposed_by, Proposer::Collaborator);
        let extra = r#"{"proposed_by":"amason","commission_pct":8.5,"payout_day":5,"start_date":"2027-01-01","status":"agreed"}"#;
        assert!(serde_json::from_str::<Proposal>(extra).is_err());
        let open = r#"{"collaborator_id":3,"commission_pct":10,"payout_day":1,"start_date":"2027-01-01","comment":"first"}"#;
        assert!(serde_json::from_str::<OpenAgreement>(open).is_ok());
    }

    #[test]
    fn a_reason_is_required() {
        assert!(reason("  ".into()).is_err());
        assert_eq!(reason(" breach ".into()).unwrap(), "breach");
        assert!(reason("x".repeat(REASON_MAX + 1)).is_err());
    }

    #[test]
    fn only_allowed_statuses_pass() {
        assert!(require_status("agreed", &["agreed", "suspended"]).is_ok());
        assert!(require_status("rejected", &["negotiating"]).is_err());
        assert!(require_status("terminated", &["agreed", "suspended"]).is_err());
    }
}
