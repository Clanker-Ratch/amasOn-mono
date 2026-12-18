//! One invoice for several delivery notes of the same customer (PED-02), and
//! the list of invoices with their status. Unlike the hand-filled invoice, it
//! is also recorded in `invoice`, so `v_invoice` gives its status and the
//! delivery notes it groups keep its id.

use axum::{
    Json,
    extract::{Query, State, rejection::JsonRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{ISSUE, IssuedDocuments, Kind, day, invalid, optional_text, pdf, store, write};
use crate::{
    AppState, audit,
    auth::EmployeeAccess,
    documents::{Tx, database_error},
    error::AppError,
    tables::sql,
};

const MAX_NOTES: usize = 50;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GroupForm {
    number: String,
    /// Issue date, `YYYY-MM-DD`.
    date: String,
    /// `YYYY-MM-DD`; the issue date when missing.
    due_date: Option<String>,
    customer_id: i32,
    delivery_note_ids: Vec<i32>,
    /// Instalments from 1 up to the customer's maximum; 1 when missing.
    installments: Option<u8>,
    notes: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct UnbilledQuery {
    customer_id: i32,
}

#[derive(Serialize)]
pub(super) struct UnbilledNote {
    id: i32,
    number: String,
    order_id: i32,
    order_number: String,
    delivery_date: Option<String>,
    total_cents: i64,
}

#[derive(Deserialize)]
pub(super) struct InvoiceQuery {
    status: Option<String>,
    customer_id: Option<i32>,
}

#[derive(Serialize)]
pub(super) struct InvoiceRow {
    id: i32,
    number: String,
    customer_id: i32,
    customer_name: String,
    issue_date: String,
    due_date: String,
    total_cents: i64,
    status: String,
    delivery_notes: i64,
}

async fn require_issue(state: &AppState, caller: &EmployeeAccess) -> Result<(), AppError> {
    if caller.allows(&state.database, ISSUE).await? {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

/// The delivery notes of a customer that no invoice groups yet. Orders that
/// were cancelled after their note do not count.
pub(super) async fn unbilled(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Query(query): Query<UnbilledQuery>,
) -> Result<Json<Vec<UnbilledNote>>, AppError> {
    require_issue(&state, &caller).await?;
    let notes = sqlx::query_as::<_, (i32, String, i32, String, Option<String>, i64)>(&sql(
        "SELECT d.id, d.number, d.order_id, o.number AS order_number,
                CAST(d.delivery_date AS CHAR) AS delivery_date, v.total_cents
         FROM {prefix}delivery_note d
         JOIN {prefix}v_customer_order v ON v.id = d.order_id
         JOIN {prefix}customer_order o ON o.id = d.order_id
         WHERE d.invoice_id IS NULL AND o.customer_id = ? AND o.status <> 'cancelled'
         ORDER BY d.id",
    ))
    .bind(query.customer_id)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(
        notes
            .into_iter()
            .map(
                |(id, number, order_id, order_number, delivery_date, total_cents)| UnbilledNote {
                    id,
                    number,
                    order_id,
                    order_number,
                    delivery_date,
                    total_cents,
                },
            )
            .collect(),
    ))
}

/// Invoices newest first, with the status `v_invoice` works out.
pub(super) async fn list(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    Query(query): Query<InvoiceQuery>,
) -> Result<Json<Vec<InvoiceRow>>, AppError> {
    require_issue(&state, &caller).await?;
    if let Some(status) = &query.status
        && !matches!(status.as_str(), "pending" | "paid" | "overdue" | "voided")
    {
        return Err(invalid("The status is pending, paid, overdue or voided"));
    }
    let rows = sqlx::query_as::<_, (i32, String, i32, String, String, String, i64, String, i64)>(&sql(
        "SELECT i.id, i.number, i.customer_id, c.name AS customer_name,
                CAST(i.issue_date AS CHAR) AS issue_date, CAST(i.due_date AS CHAR) AS due_date,
                CAST(i.total_cents AS SIGNED) AS total_cents, CAST(i.status AS CHAR) AS status,
                (SELECT COUNT(*) FROM {prefix}delivery_note d WHERE d.invoice_id = i.id) AS delivery_notes
         FROM {prefix}v_invoice i JOIN {prefix}customer c ON c.id = i.customer_id
         WHERE (? IS NULL OR i.status = ?) AND (? IS NULL OR i.customer_id = ?)
         ORDER BY i.issue_date DESC, i.id DESC
         LIMIT 200",
    ))
    .bind(&query.status)
    .bind(&query.status)
    .bind(query.customer_id)
    .bind(query.customer_id)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(
                    id,
                    number,
                    customer_id,
                    customer_name,
                    issue_date,
                    due_date,
                    total_cents,
                    status,
                    delivery_notes,
                )| InvoiceRow {
                    id,
                    number,
                    customer_id,
                    customer_name,
                    issue_date,
                    due_date,
                    total_cents,
                    status,
                    delivery_notes,
                },
            )
            .collect(),
    ))
}

/// Issues the invoice: its lines are the lines of each order, with the price
/// and VAT the order kept, so the total matches what the orders add up to.
pub(super) async fn create(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<GroupForm>, JsonRejection>,
) -> Result<(StatusCode, Json<IssuedDocuments>), AppError> {
    let Json(form) = body.map_err(|_| invalid("Invalid invoice request"))?;
    let input = validate(&form)?;
    require_issue(&state, &caller).await?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let customer = customer(&mut tx, form.customer_id).await?;
    if i64::from(input.installments) > customer.max_installments {
        return Err(invalid("The customer does not allow that many instalments"));
    }
    let lines = note_lines(&mut tx, form.customer_id, &input.ids).await?;
    let sheet = pdf::Sheet {
        kind: Kind::Invoice,
        number: input.number,
        date: input.date,
        due_date: Some(input.due_date),
        customer_name: customer.name,
        tax_id: customer.tax_id,
        address: customer.address,
        delivery_address: None,
        lines,
        tax_rate: None,
        notes: input.notes,
    };
    let totals = sheet
        .totals()
        .ok_or_else(|| AppError::Internal("A grouped invoice has no totals".into()))?;
    let pending = write(&mut tx, caller.user_id, &sheet, None).await?;
    let invoice_id = insert(
        &mut tx,
        &caller,
        &sheet,
        form.customer_id,
        &totals,
        &input.ids,
        input.installments,
    )
    .await?;
    audit::record(
        &mut tx,
        caller.user_id,
        "update",
        "invoice_delivery_notes",
        i64::from(invoice_id),
        None,
        Some(json!({"invoice_id": invoice_id, "delivery_note_ids": input.ids})),
    )
    .await?;
    let (pdf, csv) = store(&state, tx, pending).await?;
    Ok((StatusCode::CREATED, Json(IssuedDocuments { pdf, csv })))
}

struct Input {
    number: String,
    date: chrono::NaiveDate,
    due_date: chrono::NaiveDate,
    ids: Vec<i32>,
    installments: u8,
    notes: Option<String>,
}

fn validate(form: &GroupForm) -> Result<Input, AppError> {
    let number = form.number.trim().to_owned();
    if number.is_empty()
        || number.len() > 20
        || !number
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(invalid(
            "The number has 1 to 20 letters, digits, '-', '_' or '.'",
        ));
    }
    let date = day(&form.date)?;
    let due_date = form
        .due_date
        .as_deref()
        .map(day)
        .transpose()?
        .unwrap_or(date);
    if due_date < date {
        return Err(invalid("The due date cannot be before the issue date"));
    }
    let mut ids = form.delivery_note_ids.clone();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > MAX_NOTES || ids.len() != form.delivery_note_ids.len() {
        return Err(invalid("Pick between 1 and 50 different delivery notes"));
    }
    let installments = form.installments.unwrap_or(1);
    if !(1..=3).contains(&installments) {
        return Err(invalid("An invoice has 1 to 3 instalments"));
    }
    Ok(Input {
        number,
        date,
        due_date,
        ids,
        installments,
        notes: optional_text(form.notes.as_deref(), "notes", 300)?,
    })
}

type CustomerRow = (String, String, Option<String>, Option<String>, i64);

struct Customer {
    name: String,
    tax_id: String,
    address: String,
    max_installments: i64,
}

async fn customer(tx: &mut Tx<'_>, id: i32) -> Result<Customer, AppError> {
    let row: Option<CustomerRow> = sqlx::query_as(&sql(
        "SELECT name, tax_id, address, city, CAST(max_installments AS SIGNED)
         FROM {prefix}customer WHERE id=? AND active=1",
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    let Some((name, tax_id, address, city, max_installments)) = row else {
        return Err(AppError::NotFound("Customer"));
    };
    let address = match (address, city) {
        (Some(address), Some(city)) => format!("{address}, {city}"),
        (Some(address), None) => address,
        _ => {
            return Err(AppError::Unprocessable {
                code: "CUSTOMER_WITHOUT_ADDRESS",
                message: "The customer has no address to invoice".into(),
            });
        }
    };
    Ok(Customer {
        name,
        tax_id,
        address,
        max_installments,
    })
}

/// Locks the notes and turns the lines of their orders into invoice lines.
/// Every note must belong to the customer and be unbilled.
async fn note_lines(
    tx: &mut Tx<'_>,
    customer: i32,
    ids: &[i32],
) -> Result<Vec<pdf::SheetLine>, AppError> {
    let marks = vec!["?"; ids.len()].join(",");
    let query = sql(&format!(
        "SELECT d.id, d.invoice_id, o.customer_id, CAST(o.status AS CHAR)
         FROM {{prefix}}delivery_note d JOIN {{prefix}}customer_order o ON o.id = d.order_id
         WHERE d.id IN ({marks}) FOR UPDATE"
    ));
    let mut found = sqlx::query_as::<_, (i32, Option<i32>, i32, String)>(&query);
    for id in ids {
        found = found.bind(id);
    }
    let found = found.fetch_all(&mut **tx).await.map_err(database_error)?;
    if found.len() != ids.len() {
        return Err(AppError::NotFound("Delivery note"));
    }
    for (_, invoice, owner, status) in &found {
        if *owner != customer {
            return Err(AppError::Unprocessable {
                code: "DELIVERY_NOTE_CUSTOMER_MISMATCH",
                message: "Every delivery note must belong to the invoiced customer".into(),
            });
        }
        if invoice.is_some() {
            return Err(AppError::Conflict {
                code: "DELIVERY_NOTE_ALREADY_INVOICED",
                message: "A delivery note is already in an invoice",
            });
        }
        if status == "cancelled" {
            return Err(AppError::Unprocessable {
                code: "ORDER_CANCELLED",
                message: "A cancelled order cannot be invoiced".into(),
            });
        }
    }
    let query = sql(&format!(
        "SELECT d.number, p.name, l.quantity, l.unit_price_cents,
                CAST(ROUND(l.vat_rate * 100) AS SIGNED)
         FROM {{prefix}}delivery_note d
         JOIN {{prefix}}order_line l ON l.order_id = d.order_id
         JOIN {{prefix}}product p ON p.id = l.product_id
         WHERE d.id IN ({marks}) ORDER BY d.id, l.id"
    ));
    let mut rows = sqlx::query_as::<_, (String, String, i64, i64, i64)>(&query);
    for id in ids {
        rows = rows.bind(id);
    }
    let rows = rows.fetch_all(&mut **tx).await.map_err(database_error)?;
    if rows.is_empty() {
        return Err(AppError::Unprocessable {
            code: "NOTHING_TO_INVOICE",
            message: "The delivery notes have no order lines".into(),
        });
    }
    Ok(rows
        .into_iter()
        .map(|(note, product, quantity, price, vat)| pdf::SheetLine {
            description: description(&note, &product),
            quantity,
            unit_price_cents: Some(price),
            tax_hundredths: u32::try_from(vat).ok(),
        })
        .collect())
}

/// "AL-1 Screws", cut to the 80 characters a line may hold.
fn description(note: &str, product: &str) -> String {
    let text = format!("{note} {product}");
    text.chars()
        .map(|c| if crate::pdf::printable(c) { c } else { '?' })
        .take(80)
        .collect()
}

async fn insert(
    tx: &mut Tx<'_>,
    caller: &EmployeeAccess,
    sheet: &pdf::Sheet,
    customer: i32,
    totals: &pdf::Totals,
    ids: &[i32],
    installments: u8,
) -> Result<i32, AppError> {
    let tax: i64 = totals.taxes.iter().map(|(_, tax)| tax).sum();
    let due = sheet.due_date.unwrap_or(sheet.date);
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}invoice
           (number, customer_id, issue_date, due_date, base_cents, tax_cents, installments, issued_by)
         VALUES (?,?,?,?,?,?,?,?)",
    ))
    .bind(&sheet.number)
    .bind(customer)
    .bind(sheet.date.to_string())
    .bind(due.to_string())
    .bind(totals.base)
    .bind(tax)
    .bind(installments)
    .bind(caller.user_id)
    .execute(&mut **tx)
    .await;
    let invoice_id = match result {
        Ok(done) => i32::try_from(done.last_insert_id())
            .map_err(|_| AppError::Internal("Invoice id out of range".into()))?,
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|error| error.is_unique_violation()) =>
        {
            return Err(AppError::Conflict {
                code: "DUPLICATE_NUMBER",
                message: "A document with this number already exists",
            });
        }
        Err(error) => return Err(database_error(error)),
    };
    let marks = vec!["?"; ids.len()].join(",");
    let query = sql(&format!(
        "UPDATE {{prefix}}delivery_note SET invoice_id=? WHERE id IN ({marks})"
    ));
    let mut update = sqlx::query(&query).bind(invoice_id);
    for id in ids {
        update = update.bind(id);
    }
    update.execute(&mut **tx).await.map_err(database_error)?;
    Ok(invoice_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> GroupForm {
        GroupForm {
            number: "F-1".into(),
            date: "2026-12-18".into(),
            due_date: None,
            customer_id: 1,
            delivery_note_ids: vec![3, 1],
            installments: None,
            notes: None,
        }
    }

    #[test]
    fn the_due_date_defaults_to_the_issue_date_and_ids_are_sorted() {
        let input = validate(&form()).unwrap();
        assert_eq!(input.due_date, input.date);
        assert_eq!(input.ids, [1, 3]);
        assert_eq!(input.installments, 1);
    }

    #[test]
    fn rejects_bad_requests() {
        let mut empty = form();
        empty.delivery_note_ids.clear();
        assert!(validate(&empty).is_err());
        let mut repeated = form();
        repeated.delivery_note_ids = vec![2, 2];
        assert!(validate(&repeated).is_err());
        let mut early = form();
        early.due_date = Some("2026-12-17".into());
        assert!(validate(&early).is_err());
        let mut many = form();
        many.installments = Some(4);
        assert!(validate(&many).is_err());
        let mut number = form();
        number.number = "F 1".into();
        assert!(validate(&number).is_err());
    }

    #[test]
    fn a_line_description_fits_the_sheet() {
        assert_eq!(description("AL-1", "Screws"), "AL-1 Screws");
        assert_eq!(description("AL-1", &"x".repeat(200)).chars().count(), 80);
    }
}
