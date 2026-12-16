//! Delivery notes and invoices filled in by hand. Each one becomes a PDF that
//! is stored as a document in a shared folder ("Delivery notes" or
//! "Invoices"), so the audit log and the document permissions apply to it as
//! to any other file. Heads of department and administrators may issue them.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::{
    Document, DocumentStorage, Tx, Upload, database_error, insert_document, invalid, record_id,
    write_error,
};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

mod pdf;

use pdf::Kind;

const MAX_LINES: usize = 25;
const MAX_QUANTITY: i64 = 1_000_000;
const MAX_UNIT_PRICE_CENTS: i64 = 100_000_000;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/delivery-notes", post(create_delivery_note))
        .route("/api/v1/invoices", post(create_invoice))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Customer {
    name: String,
    tax_id: String,
    address: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Line {
    description: String,
    quantity: i64,
    /// Required on invoices; a delivery note lists goods without prices.
    unit_price_cents: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Form {
    number: String,
    /// `YYYY-MM-DD`.
    date: String,
    /// Invoices only, `YYYY-MM-DD`.
    due_date: Option<String>,
    customer: Customer,
    /// Delivery notes only; the customer's address when missing.
    delivery_address: Option<String>,
    lines: Vec<Line>,
    /// VAT percentage, invoices only.
    tax_rate: Option<u8>,
    notes: Option<String>,
}

async fn create_delivery_note(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
) -> Result<(StatusCode, Json<Document>), AppError> {
    create(state, caller, body, Kind::DeliveryNote).await
}

async fn create_invoice(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
) -> Result<(StatusCode, Json<Document>), AppError> {
    create(state, caller, body, Kind::Invoice).await
}

async fn create(
    state: AppState,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
    kind: Kind,
) -> Result<(StatusCode, Json<Document>), AppError> {
    let Json(form) = body.map_err(|_| invalid("Invalid billing document request"))?;
    let sheet = validate(form, kind)?;
    let file = pdf::render(&sheet);

    let mut tx = state.database.begin().await.map_err(database_error)?;
    if !may_issue(&mut tx, caller.user_id).await? {
        return Err(AppError::Forbidden);
    }
    let folder_id = billing_folder(&mut tx, caller.user_id, kind).await?;
    let name = format!("{} {}.pdf", kind.title(), sheet.number);
    let taken: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}document WHERE folder_id=? AND name=? AND active=1)",
    ))
    .bind(folder_id)
    .bind(&name)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if taken {
        return Err(AppError::Conflict {
            code: "DUPLICATE_NUMBER",
            message: "A document with this number already exists",
        });
    }

    let upload = Upload {
        folder_id,
        name,
        mime_type: "application/pdf".into(),
        file: Bytes::from(file),
    };
    let key = Uuid::new_v4();
    state.document_storage.store(key, &upload.file).await?;
    let created = insert_document(&mut tx, caller.user_id, &upload, &key.to_string()).await;
    let document = match created {
        Ok(document) => document,
        Err(error) => {
            let _ = state.document_storage.remove(key).await;
            return Err(error);
        }
    };
    // What was issued, beside the generic document entry.
    audit::record(
        &mut tx,
        caller.user_id,
        "create",
        kind.entity(),
        document.id,
        None,
        Some(sheet.to_json()),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(document)))
}

/// Heads of department and administrators issue delivery notes and
/// invoices (PO decision, 2026-12-16).
async fn may_issue(tx: &mut Tx<'_>, user: i32) -> Result<bool, AppError> {
    sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE id=? AND active=1
         AND (type='admin' OR (type='employee' AND is_department_head=1)))",
    ))
    .bind(user)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)
}

/// The shared top-level folder of the kind, created on first use. The
/// documents module lets heads of department read it by its name.
async fn billing_folder(tx: &mut Tx<'_>, user: i32, kind: Kind) -> Result<i32, AppError> {
    let name = kind.folder();
    let existing: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}folder WHERE parent_folder_id IS NULL
         AND department_id IS NULL AND name=? ORDER BY id LIMIT 1 FOR UPDATE",
    ))
    .bind(name)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}folder (name,parent_folder_id,department_id,customer_id,owner_id,created_at)
         VALUES (?,NULL,NULL,NULL,?,UTC_TIMESTAMP())",
    ))
    .bind(name)
    .bind(user)
    .execute(&mut **tx)
    .await
    .map_err(write_error)?;
    let id = record_id(result.last_insert_id())?;
    audit::record(
        tx,
        user,
        "create",
        "folder",
        id,
        None,
        Some(json!({"name": name, "parent_id": null, "department_id": null})),
    )
    .await?;
    Ok(id)
}

fn validate(form: Form, kind: Kind) -> Result<pdf::Sheet, AppError> {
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
    let due_date = form.due_date.as_deref().map(day).transpose()?;
    let customer_name = text(&form.customer.name, "customer name", 1, 100)?;
    let tax_id = text(&form.customer.tax_id, "customer tax ID", 1, 20)?;
    let address = text(&form.customer.address, "customer address", 1, 200)?;
    let notes = optional_text(form.notes.as_deref(), "notes", 300)?;

    if form.lines.is_empty() || form.lines.len() > MAX_LINES {
        return Err(invalid("A document has between 1 and 25 lines"));
    }
    let mut lines = Vec::with_capacity(form.lines.len());
    for line in &form.lines {
        let description = text(&line.description, "line description", 1, 80)?;
        if !(1..=MAX_QUANTITY).contains(&line.quantity) {
            return Err(invalid("Quantities go from 1 to 1,000,000"));
        }
        let unit_price_cents = match (kind, line.unit_price_cents) {
            (Kind::Invoice, Some(price)) if (0..=MAX_UNIT_PRICE_CENTS).contains(&price) => {
                Some(price)
            }
            (Kind::Invoice, _) => {
                return Err(invalid(
                    "Every invoice line needs a unit price from 0 to 1,000,000.00",
                ));
            }
            (Kind::DeliveryNote, None) => None,
            (Kind::DeliveryNote, Some(_)) => {
                return Err(invalid("Delivery note lines have no price"));
            }
        };
        lines.push(pdf::SheetLine {
            description,
            quantity: line.quantity,
            unit_price_cents,
        });
    }

    let (due_date, tax_rate, delivery_address) = match kind {
        Kind::Invoice => {
            if form.delivery_address.is_some() {
                return Err(invalid("Invoices have no delivery address"));
            }
            let due = due_date.unwrap_or(date);
            if due < date {
                return Err(invalid("The due date cannot be before the issue date"));
            }
            let rate = form
                .tax_rate
                .ok_or_else(|| invalid("Invoices need a VAT rate"))?;
            if rate > 100 {
                return Err(invalid("The VAT rate goes from 0 to 100"));
            }
            (Some(due), Some(rate), None)
        }
        Kind::DeliveryNote => {
            if due_date.is_some() || form.tax_rate.is_some() {
                return Err(invalid("Delivery notes have no due date or VAT"));
            }
            let delivery =
                optional_text(form.delivery_address.as_deref(), "delivery address", 200)?;
            (
                None,
                None,
                Some(delivery.unwrap_or_else(|| address.clone())),
            )
        }
    };

    Ok(pdf::Sheet {
        kind,
        number,
        date,
        due_date,
        customer_name,
        tax_id,
        address,
        delivery_address,
        lines,
        tax_rate,
        notes,
    })
}

fn day(value: &str) -> Result<NaiveDate, AppError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| invalid("Dates use the YYYY-MM-DD format"))
}

fn text(value: &str, field: &str, min: usize, max: usize) -> Result<String, AppError> {
    let value = value.trim();
    let length = value.chars().count();
    if length < min || length > max {
        return Err(invalid(&format!(
            "The {field} has between {min} and {max} characters"
        )));
    }
    if !value.chars().all(pdf::printable) {
        return Err(invalid(&format!(
            "The {field} can only use Latin letters, digits and punctuation"
        )));
    }
    Ok(value.to_owned())
}

fn optional_text(value: Option<&str>, field: &str, max: usize) -> Result<Option<String>, AppError> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => text(value, field, 1, max).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(kind: Kind) -> Form {
        let invoice = kind == Kind::Invoice;
        Form {
            number: "F-2026.001".into(),
            date: "2026-12-16".into(),
            due_date: None,
            customer: Customer {
                name: "Ferretería Núñez".into(),
                tax_id: "B12345678".into(),
                address: "Calle Mayor 1, Madrid".into(),
            },
            delivery_address: None,
            lines: vec![Line {
                description: "Caja de tornillos".into(),
                quantity: 3,
                unit_price_cents: invoice.then_some(1250),
            }],
            tax_rate: invoice.then_some(21),
            notes: None,
        }
    }

    #[test]
    fn an_invoice_defaults_its_due_date_to_the_issue_date() {
        let sheet = validate(form(Kind::Invoice), Kind::Invoice).ok().unwrap();
        assert_eq!(sheet.due_date, Some(sheet.date));
        assert_eq!(sheet.totals(), Some((3750, 788, 4538)));
    }

    #[test]
    fn a_delivery_note_ships_to_the_customer_address_by_default() {
        let sheet = validate(form(Kind::DeliveryNote), Kind::DeliveryNote)
            .ok()
            .unwrap();
        assert_eq!(
            sheet.delivery_address.as_deref(),
            Some("Calle Mayor 1, Madrid")
        );
        assert_eq!(sheet.totals(), None);
    }

    #[test]
    fn rejects_bad_forms() {
        let mut bad_number = form(Kind::Invoice);
        bad_number.number = "F/1".into();
        let mut no_price = form(Kind::Invoice);
        no_price.lines[0].unit_price_cents = None;
        let mut priced_note = form(Kind::DeliveryNote);
        priced_note.lines[0].unit_price_cents = Some(1);
        let mut no_lines = form(Kind::Invoice);
        no_lines.lines.clear();
        let mut early_due = form(Kind::Invoice);
        early_due.due_date = Some("2026-12-01".into());
        let mut emoji = form(Kind::Invoice);
        emoji.customer.name = "Shop 😀".into();
        let mut zero = form(Kind::DeliveryNote);
        zero.lines[0].quantity = 0;

        for (bad, kind) in [
            (bad_number, Kind::Invoice),
            (no_price, Kind::Invoice),
            (priced_note, Kind::DeliveryNote),
            (no_lines, Kind::Invoice),
            (early_due, Kind::Invoice),
            (emoji, Kind::Invoice),
            (zero, Kind::DeliveryNote),
        ] {
            assert!(matches!(
                validate(bad, kind),
                Err(AppError::InvalidRequest(_))
            ));
        }
    }
}
