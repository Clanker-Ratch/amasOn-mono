//! Delivery notes and invoices filled in by hand. Each becomes a PDF and CSV
//! stored as documents in a shared folder ("Delivery notes" or
//! "Invoices"), so the audit log and the document permissions apply to it as
//! to any other file. It needs `billing.issue`, which belongs to the
//! administration department (PO decision, 2026-12-16); the administrator
//! passes as always. A delivery note can name the order it delivers: then it
//! is also recorded in `delivery_note`, one for each order (PED-01).
//! A parcel handed over with the receiver's ID and signature gets its own
//! delivery note too, drawn by the API with the signature on it.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::{
    Document, DocumentStorage, Tx, Upload, database_error, insert_document, invalid, record_id,
    write_error,
};
use crate::{AppState, audit, auth::EmployeeAccess, error::AppError, tables::sql};

mod csv;
mod grouped;
mod pdf;

use pdf::Kind;
pub(crate) use pdf::Received;

/// Permission code, also named in the folder rule of `documents.rs`.
const ISSUE: &str = "billing.issue";
const MAX_LINES: usize = 25;
const MAX_QUANTITY: i64 = 1_000_000;
const MAX_UNIT_PRICE_CENTS: i64 = 100_000_000;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/delivery-notes", post(create_delivery_note))
        .route("/api/v1/delivery-notes/unbilled", get(grouped::unbilled))
        .route("/api/v1/invoices", post(create_invoice).get(grouped::list))
        .route(
            "/api/v1/invoices/from-delivery-notes",
            post(grouped::create),
        )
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
    /// Delivery notes only: invoices are numbered by the API.
    number: Option<String>,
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
    /// Delivery notes only: the order it delivers.
    order_id: Option<i32>,
}

#[derive(Serialize)]
struct IssuedDocuments {
    #[serde(flatten)]
    pdf: Document,
    csv: Document,
}

async fn create_delivery_note(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
) -> Result<(StatusCode, Json<IssuedDocuments>), AppError> {
    create(state, caller, body, Kind::DeliveryNote).await
}

async fn create_invoice(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
) -> Result<(StatusCode, Json<IssuedDocuments>), AppError> {
    create(state, caller, body, Kind::Invoice).await
}

async fn create(
    state: AppState,
    caller: EmployeeAccess,
    body: Result<Json<Form>, JsonRejection>,
    kind: Kind,
) -> Result<(StatusCode, Json<IssuedDocuments>), AppError> {
    let Json(form) = body.map_err(|_| invalid("Invalid billing document request"))?;
    let order_id = form.order_id;
    if kind == Kind::Invoice && order_id.is_some() {
        return Err(invalid("Invoices are not linked to an order"));
    }
    let sheet = validate(form, kind)?;

    if !caller.allows(&state.database, ISSUE).await? {
        return Err(AppError::Forbidden);
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let mut sheet = sheet;
    if kind == Kind::Invoice {
        sheet.number = next_invoice_number(&mut tx, sheet.date).await?;
    }
    let pending = write(&mut tx, caller.user_id, &sheet, order_id).await?;
    let (pdf, csv) = store(&state, tx, pending).await?;
    Ok((StatusCode::CREATED, Json(IssuedDocuments { pdf, csv })))
}

/// The invoice of a manual order (PED-03), drawn from the order's lines and
/// its shipping, with the VAT of each line.
pub(crate) struct OrderInvoice {
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    pub customer_name: String,
    pub tax_id: String,
    pub address: String,
    pub lines: Vec<OrderInvoiceLine>,
    pub notes: Option<String>,
}

pub(crate) struct OrderInvoiceLine {
    pub description: String,
    pub quantity: i64,
    pub unit_price_cents: i64,
    /// Hundredths of a percent: 21% is 2100.
    pub tax_hundredths: u32,
}

/// An invoice written in the caller's transaction: its PDF still has to be
/// stored with [`store`], which commits.
pub(crate) struct PendingInvoice {
    documents: Pending,
    total_cents: i64,
}

impl PendingInvoice {
    pub(crate) fn total_cents(&self) -> i64 {
        self.total_cents
    }

    pub(crate) fn pdf_name(&self) -> &str {
        &self.documents.pdf_upload.name
    }

    pub(crate) fn pdf_bytes(&self) -> Bytes {
        self.documents.pdf_upload.file.clone()
    }
}

/// Writes the invoice of an order in the caller's transaction. Placing the
/// order is what allows it, so it does not ask for `billing.issue`.
pub(crate) async fn write_order_invoice(
    tx: &mut Tx<'_>,
    user: i32,
    order_id: i32,
    invoice: OrderInvoice,
) -> Result<PendingInvoice, AppError> {
    let sheet = pdf::Sheet {
        kind: Kind::Invoice,
        number: next_invoice_number(tx, invoice.date).await?,
        date: invoice.date,
        due_date: Some(invoice.due_date),
        customer_name: invoice.customer_name,
        tax_id: invoice.tax_id,
        address: invoice.address,
        delivery_address: None,
        lines: invoice
            .lines
            .into_iter()
            .map(|line| pdf::SheetLine {
                description: line.description,
                quantity: line.quantity,
                unit_price_cents: Some(line.unit_price_cents),
                tax_hundredths: Some(line.tax_hundredths),
            })
            .collect(),
        tax_rate: None,
        notes: invoice.notes,
        received: None,
    };
    let total_cents = sheet
        .totals()
        .map(|totals| totals.total)
        .ok_or_else(|| AppError::Internal("An order invoice has no totals".into()))?;
    let documents = write(tx, user, &sheet, Some(order_id)).await?;
    Ok(PendingInvoice {
        documents,
        total_cents,
    })
}

/// Stores the PDF of an invoice written by [`write_order_invoice`] and
/// commits the transaction. Answers the PDF document.
pub(crate) async fn store_order_invoice(
    state: &AppState,
    tx: Tx<'_>,
    invoice: PendingInvoice,
) -> Result<Document, AppError> {
    store(state, tx, invoice.documents)
        .await
        .map(|(pdf, _)| pdf)
}

/// A parcel handed over to its receiver, who gave an ID and signed.
pub(crate) struct SignedDelivery {
    pub tracking_code: String,
    pub date: NaiveDate,
    pub recipient_name: String,
    pub address: String,
    /// The order the parcel belongs to, if any.
    pub order_number: Option<String>,
    /// The pickup point that handed it over; none when a driver did.
    pub pickup_point: Option<String>,
    pub received: Received,
}

/// A signed delivery note written in the caller's transaction: its files
/// still have to be stored with [`store_signed_delivery_note`], which commits.
pub(crate) struct PendingDeliveryNote(Pending);

/// Writes the delivery note of a handed-over parcel, numbered with its
/// tracking code. It goes to the same shared folder as the hand-filled ones.
/// The signature picture is stored with it under `signature_key`. Being the
/// driver or the pickup point of the parcel is what allows it, so it does not
/// ask for `billing.issue`.
pub(crate) async fn write_signed_delivery_note(
    tx: &mut Tx<'_>,
    user: i32,
    delivery: SignedDelivery,
    signature_key: Uuid,
) -> Result<PendingDeliveryNote, AppError> {
    let signature = Bytes::from(delivery.received.signature.bytes.clone());
    let notes = match (&delivery.order_number, &delivery.pickup_point) {
        (Some(order), Some(point)) => Some(format!("Order {order}. Handed over at {point}")),
        (Some(order), None) => Some(format!("Order {order}")),
        (None, Some(point)) => Some(format!("Handed over at {point}")),
        (None, None) => None,
    };
    let sheet = pdf::Sheet {
        kind: Kind::DeliveryNote,
        number: delivery.tracking_code.clone(),
        date: delivery.date,
        due_date: None,
        customer_name: delivery.recipient_name,
        tax_id: delivery.received.id_number.clone(),
        address: delivery.address,
        delivery_address: None,
        lines: vec![pdf::SheetLine {
            description: format!("Parcel {}", delivery.tracking_code),
            quantity: 1,
            unit_price_cents: None,
            tax_hundredths: None,
        }],
        tax_rate: None,
        notes,
        received: Some(delivery.received),
    };
    let mut pending = write(tx, user, &sheet, None).await?;
    pending.extra = Some((signature_key, signature));
    Ok(PendingDeliveryNote(pending))
}

/// Stores the files of a signed delivery note and commits. Answers the PDF.
pub(crate) async fn store_signed_delivery_note(
    state: &AppState,
    tx: Tx<'_>,
    note: PendingDeliveryNote,
) -> Result<Document, AppError> {
    store(state, tx, note.0).await.map(|(pdf, _)| pdf)
}

/// Invoices are numbered by the API, never by hand (PO, December 18, 2026):
/// one series a year, `F26-0000`, `F26-0001`… and `F27-0000` in 2027. The
/// last number of each year is kept in `setting` and locked until the
/// caller's transaction ends, so two invoices never share a number and a
/// failed one gives its number back.
pub(crate) async fn next_invoice_number(
    tx: &mut Tx<'_>,
    date: NaiveDate,
) -> Result<String, AppError> {
    let year = date.year();
    let key = format!("invoice_number_{year}");
    sqlx::query(&sql(
        "INSERT INTO {prefix}setting (setting_key,setting_value,description)
         VALUES (?,'0','Last invoice number of the year, given by the API')
         ON DUPLICATE KEY UPDATE setting_value=CAST(setting_value AS UNSIGNED)+1",
    ))
    .bind(&key)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    let value: String = sqlx::query_scalar(&sql(
        "SELECT setting_value FROM {prefix}setting WHERE setting_key=? FOR UPDATE",
    ))
    .bind(&key)
    .fetch_one(&mut **tx)
    .await
    .map_err(database_error)?;
    let number: u32 = value
        .parse()
        .map_err(|_| AppError::Internal("Invalid invoice counter in settings".into()))?;
    Ok(invoice_number(year, number))
}

/// 2026 and 7 → `F26-0007`.
fn invoice_number(year: i32, number: u32) -> String {
    format!("F{:02}-{number:04}", year.rem_euclid(100))
}

/// The rows of a billing document, written but with their files not yet stored.
struct Pending {
    pdf: Document,
    csv: Document,
    pdf_key: Uuid,
    csv_key: Uuid,
    pdf_upload: Upload,
    csv_upload: Upload,
    /// Another file stored with them, such as the picture of a signature.
    extra: Option<(Uuid, Bytes)>,
}

/// Writes the document rows and the audit entry in the caller's
/// transaction. A delivery note with an order is also recorded in
/// `delivery_note`; an invoice only names the order in the log.
async fn write(
    tx: &mut Tx<'_>,
    user: i32,
    sheet: &pdf::Sheet,
    order_id: Option<i32>,
) -> Result<Pending, AppError> {
    let kind = sheet.kind;
    let folder_id = billing_folder(tx, user, kind).await?;
    let stem = format!("{} {}", kind.title(), sheet.number);
    let pdf_upload = Upload {
        folder_id,
        name: format!("{stem}.pdf"),
        mime_type: "application/pdf".into(),
        file: Bytes::from(pdf::render(sheet)),
    };
    let csv_upload = Upload {
        folder_id,
        name: format!("{stem}.csv"),
        mime_type: "text/csv".into(),
        file: Bytes::from(csv::render(sheet)),
    };
    let taken: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}document WHERE folder_id=? AND name IN (?,?) AND active=1
         LIMIT 1 FOR UPDATE",
    ))
    .bind(folder_id)
    .bind(&pdf_upload.name)
    .bind(&csv_upload.name)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?;
    if taken.is_some() {
        return Err(AppError::Conflict {
            code: "DUPLICATE_NUMBER",
            message: "A document with this number already exists",
        });
    }
    if let Some(order) = order_id
        && kind == Kind::DeliveryNote
    {
        link_order(tx, order, sheet).await?;
    }

    let pdf_key = Uuid::new_v4();
    let csv_key = Uuid::new_v4();
    let pdf = insert_document(tx, user, &pdf_upload, &pdf_key.to_string()).await?;
    let csv = insert_document(tx, user, &csv_upload, &csv_key.to_string()).await?;

    // What was issued, beside the generic document entry.
    let mut issued = sheet.to_json();
    if let Some(order) = order_id {
        issued["order_id"] = json!(order);
    }
    audit::record(
        tx,
        user,
        "create",
        kind.entity(),
        pdf.id,
        None,
        Some(issued),
    )
    .await?;
    Ok(Pending {
        pdf,
        csv,
        pdf_key,
        csv_key,
        pdf_upload,
        csv_upload,
        extra: None,
    })
}

/// Stores the files and commits. Files never outlive rows that were not
/// committed.
async fn store(
    state: &AppState,
    tx: Tx<'_>,
    pending: Pending,
) -> Result<(Document, Document), AppError> {
    let Pending {
        pdf,
        csv,
        pdf_key,
        csv_key,
        pdf_upload,
        csv_upload,
        extra,
    } = pending;
    let storage = &state.document_storage;
    let extra_key = extra.as_ref().map(|(key, _)| *key);
    let stored = async {
        storage.store(pdf_key, &pdf_upload.file).await?;
        storage.store(csv_key, &csv_upload.file).await?;
        if let Some((key, file)) = &extra {
            storage.store(*key, file).await?;
        }
        Ok::<_, files_service::StorageError>(())
    }
    .await;
    let remove_all = || async {
        let _ = storage.remove(pdf_key).await;
        let _ = storage.remove(csv_key).await;
        if let Some(key) = extra_key {
            let _ = storage.remove(key).await;
        }
    };
    if let Err(error) = stored {
        remove_all().await;
        return Err(error.into());
    }
    if let Err(error) = tx.commit().await {
        // A dropped connection can hide a successful commit. Delete files only
        // after confirming that the rows are absent.
        let committed: Result<bool, _> = sqlx::query_scalar(&sql(
            "SELECT EXISTS(SELECT 1 FROM {prefix}document WHERE id=? AND file_path=?)",
        ))
        .bind(pdf.id)
        .bind(pdf_key.to_string())
        .fetch_one(&state.database)
        .await;
        if matches!(committed, Ok(false)) {
            remove_all().await;
        }
        if !matches!(committed, Ok(true)) {
            return Err(database_error(error));
        }
    }
    Ok((pdf, csv))
}

/// Records the delivery note of an order. An order has one delivery note at
/// most, and it must go to the order's customer, recognised by the tax ID, or
/// by the name when the customer has none.
async fn link_order(tx: &mut Tx<'_>, order: i32, sheet: &pdf::Sheet) -> Result<(), AppError> {
    let found: Option<(String, Option<String>, String, bool)> =
        sqlx::query_as(&sql("SELECT CAST(o.status AS CHAR), c.tax_id, c.name,
                EXISTS(SELECT 1 FROM {prefix}delivery_note d WHERE d.order_id=o.id)
         FROM {prefix}customer_order o JOIN {prefix}customer c ON c.id=o.customer_id
         WHERE o.id=? FOR UPDATE"))
        .bind(order)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database_error)?;
    let Some((status, tax_id, name, has_note)) = found else {
        return Err(AppError::NotFound("Order"));
    };
    if has_note {
        return Err(AppError::Conflict {
            code: "ORDER_HAS_DELIVERY_NOTE",
            message: "This order already has a delivery note",
        });
    }
    if status == "cancelled" {
        return Err(AppError::Unprocessable {
            code: "ORDER_CANCELLED",
            message: "A cancelled order has no delivery note".into(),
        });
    }
    // Without a tax ID on either side the name is what identifies the customer.
    let same_customer = match tax_id.as_deref().map(str::trim) {
        Some(tax_id) => tax_id.eq_ignore_ascii_case(&sheet.tax_id),
        None => sheet.tax_id.is_empty() && name.trim().eq_ignore_ascii_case(&sheet.customer_name),
    };
    if !same_customer {
        return Err(AppError::Unprocessable {
            code: "ORDER_CUSTOMER_MISMATCH",
            message: "The delivery note goes to another customer than the order".into(),
        });
    }
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}delivery_note (number,order_id,delivery_date,created_at)
         VALUES (?,?,?,UTC_TIMESTAMP())",
    ))
    .bind(&sheet.number)
    .bind(order)
    .bind(sheet.date.to_string())
    .execute(&mut **tx)
    .await;
    match result {
        Ok(_) => Ok(()),
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|error| error.is_unique_violation()) =>
        {
            Err(AppError::Conflict {
                code: "DUPLICATE_NUMBER",
                message: "A document with this number already exists",
            })
        }
        Err(error) => Err(database_error(error)),
    }
}

/// The shared top-level folder of the kind, created on first use. The
/// documents module lets holders of `billing.issue` read it by its name.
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

/// An invoice comes back with an empty number: the API gives it one when
/// it is issued.
fn validate(form: Form, kind: Kind) -> Result<pdf::Sheet, AppError> {
    let number = match (kind, form.number.as_deref().map(str::trim)) {
        (Kind::Invoice, None) => String::new(),
        (Kind::Invoice, Some(_)) => {
            return Err(invalid("Invoice numbers are given by the system"));
        }
        (Kind::DeliveryNote, Some(number))
            if !number.is_empty()
                && number.len() <= 20
                && number
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) =>
        {
            number.to_owned()
        }
        (Kind::DeliveryNote, _) => {
            return Err(invalid(
                "The number has 1 to 20 letters, digits, '-', '_' or '.'",
            ));
        }
    };
    let date = day(&form.date)?;
    let due_date = form.due_date.as_deref().map(day).transpose()?;
    let customer_name = text(&form.customer.name, "customer name", 1, 100)?;
    // Empty when the customer has none: the documents then leave the line out.
    let tax_id = text(&form.customer.tax_id, "customer tax ID", 0, 20)?;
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
            tax_hundredths: None,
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
        received: None,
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
    if !value.chars().all(crate::pdf::printable) {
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

    pub(super) fn form(kind: Kind) -> Form {
        let invoice = kind == Kind::Invoice;
        Form {
            number: (!invoice).then(|| "A-2026.001".into()),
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
            order_id: None,
        }
    }

    #[test]
    fn invoice_numbers_have_a_series_per_year() {
        assert_eq!(invoice_number(2026, 0), "F26-0000");
        assert_eq!(invoice_number(2026, 42), "F26-0042");
        assert_eq!(invoice_number(2027, 12345), "F27-12345");
    }

    #[test]
    fn an_invoice_defaults_its_due_date_to_the_issue_date() {
        let sheet = validate(form(Kind::Invoice), Kind::Invoice).ok().unwrap();
        assert_eq!(sheet.due_date, Some(sheet.date));
        assert_eq!(
            sheet.totals(),
            Some(pdf::Totals {
                base: 3750,
                taxes: vec![(2100, 788)],
                total: 4538
            })
        );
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
        let mut bad_number = form(Kind::DeliveryNote);
        bad_number.number = Some("A/1".into());
        let mut typed_invoice_number = form(Kind::Invoice);
        typed_invoice_number.number = Some("F26-0001".into());
        let mut missing_note_number = form(Kind::DeliveryNote);
        missing_note_number.number = None;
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
            (bad_number, Kind::DeliveryNote),
            (typed_invoice_number, Kind::Invoice),
            (missing_note_number, Kind::DeliveryNote),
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
