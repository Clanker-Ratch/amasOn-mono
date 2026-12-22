//! The customer's own invoices and their PDF. An invoice is the customer's
//! when the system knows it for sure: it was issued for one of their orders
//! (a manual order) or grouped their delivery notes (`invoice.customer_id`).
//! A hand-filled invoice only carries a typed tax ID, which anyone could
//! register with, so it is never matched by it.

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State, rejection::PathRejection},
    http::{HeaderName, header},
    response::Response,
    routing::get,
};
use files_service::DocumentStorage;
use serde::Serialize;
use uuid::Uuid;

use super::{LIMIT, database_error};
use crate::{AppState, auth::CustomerAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/account/invoices", get(list))
        .route("/api/v1/account/invoices/{id}/pdf", get(download))
}

/// The invoice documents of one customer: what was issued is read from the
/// audit entry that billing writes beside each PDF. Takes the customer ID
/// twice.
const OWN_INVOICES: &str = "
    FROM {prefix}audit_log a
    JOIN {prefix}document d ON d.id = a.entity_id AND d.active = 1 AND d.trashed_at IS NULL
    LEFT JOIN {prefix}customer_order o
        ON o.id = JSON_VALUE(a.data_after, '$.order_id') AND o.customer_id = ?
    LEFT JOIN {prefix}v_invoice i
        ON i.number = JSON_VALUE(a.data_after, '$.number') AND i.customer_id = ?
    WHERE a.entity = 'invoice' AND a.action = 'create' AND (o.id IS NOT NULL OR i.id IS NOT NULL)";

#[derive(Serialize)]
struct CustomerInvoice {
    /// The ID of the PDF document, which the download takes.
    id: i32,
    number: String,
    date: String,
    due_date: Option<String>,
    total_cents: i64,
    /// Set for the invoice of a manual order.
    order_id: Option<i32>,
    /// `pending`, `paid`, `overdue` or `voided`; unknown for the invoice of a
    /// manual order, which has no payment record.
    status: Option<String>,
}

/// The columns of [`CustomerInvoice`], in order.
type Row = (
    i32,
    String,
    String,
    Option<String>,
    i64,
    Option<i32>,
    Option<String>,
);

async fn list(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<([(HeaderName, &'static str); 1], Json<Vec<CustomerInvoice>>), AppError> {
    let rows: Vec<Row> = sqlx::query_as(&sql(&format!(
        "SELECT d.id, JSON_VALUE(a.data_after, '$.number') AS number,
                JSON_VALUE(a.data_after, '$.date') AS date,
                JSON_VALUE(a.data_after, '$.due_date') AS due_date,
                CAST(JSON_VALUE(a.data_after, '$.total_cents') AS SIGNED) AS total_cents,
                o.id AS order_id, CAST(i.status AS CHAR) AS status
         {OWN_INVOICES}
         ORDER BY a.id DESC LIMIT ?"
    )))
    .bind(customer.customer_id)
    .bind(customer.customer_id)
    .bind(LIMIT)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let invoices = rows
        .into_iter()
        .map(
            |(id, number, date, due_date, total_cents, order_id, status)| CustomerInvoice {
                id,
                number,
                date,
                due_date,
                total_cents,
                order_id,
                status,
            },
        )
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(invoices),
    ))
}

async fn download(
    State(state): State<AppState>,
    customer: CustomerAccess,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Response, AppError> {
    let Path(id) = path?;
    // The same condition as the list: someone else's invoice does not exist.
    let (key, size): (String, i64) = sqlx::query_as(&sql(&format!(
        "SELECT d.file_path, d.size_bytes {OWN_INVOICES} AND d.id = ? LIMIT 1"
    )))
    .bind(customer.customer_id)
    .bind(customer.customer_id)
    .bind(id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Invoice"))?;
    let key = Uuid::parse_str(&key)
        .map_err(|_| AppError::Internal("Invalid stored document key".into()))?;
    let size = usize::try_from(size)
        .map_err(|_| AppError::Internal("Invalid stored document size".into()))?;
    let file = state.document_storage.read(key, size).await?;
    // Customers are not written to the activity log (specification, Log).
    Response::builder()
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(header::CONTENT_DISPOSITION, "attachment")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(file))
        .map_err(|_| AppError::Internal("Invoice response could not be built".into()))
}
