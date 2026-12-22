//! Manual orders (PED-03): a customer calls or writes, and an employee with
//! `orders.manage` places the order for them. Sending it does, in one
//! transaction, what the PO asked for (December 17, 2026):
//!
//! - the order and its lines, numbered `M-` and 16 random characters;
//! - its shipment from the warehouse to the customer's address, as a store
//!   order's, and the order goes straight to `in_logistics` with the shipment
//!   already `paid`: the customer pays the invoice by their billing mode, not
//!   through Redsys;
//! - the invoice, with the next number of the invoice series (`F26-0000`…)
//!   and shipping as one more line, in
//!   the "Invoices" folder of Documents. Placing the order is enough to issue
//!   it, without `billing.issue`.
//!
//! After the commit the invoice is mailed to the customer, collaborator or
//! not. A mail that fails does not undo the order: the answer says so.
//! Marketplace lines count for their seller as any other order's do.

use axum::{
    Json,
    extract::{
        Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
};
use chrono::{Datelike, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    Access, ENTITY, NewLine, Numbered, Order, check_lines, database_error, insert_lines,
    insert_numbered, notes, read,
};
use crate::{
    AppState, audit,
    documents::billing::{self, OrderInvoice, OrderInvoiceLine},
    error::AppError,
    mail::{MailFile, OutgoingMail},
    shipments::store_order::{self, OrderShipment},
    store::escape_like,
    tables::sql,
};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Phone,
    Email,
}

impl Channel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Email => "email",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewManualOrder {
    customer_id: i32,
    channel: Channel,
    notes: Option<String>,
    origin_pickup_point_id: Option<i32>,
    destination_pickup_point_id: Option<i32>,
    lines: Vec<NewLine>,
}

#[derive(Serialize)]
pub(super) struct Placed {
    order: Order,
    shipment: OrderShipment,
    invoice: Invoice,
    /// Whether the invoice reached the customer's mail server. `false` when
    /// the customer has no email, external mail is off or sending failed.
    invoice_emailed: bool,
}

#[derive(Serialize)]
struct Invoice {
    /// The PDF in Documents.
    document_id: i32,
    name: String,
    /// The order with VAT plus shipping with VAT: what the customer pays.
    total_cents: i64,
}

type CustomerRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<u8>,
    bool,
);

pub(super) async fn place(
    State(state): State<AppState>,
    access: Access,
    body: Result<Json<NewManualOrder>, JsonRejection>,
) -> Result<(StatusCode, Json<Placed>), AppError> {
    let Json(input) = body.map_err(|_| invalid("Invalid order request"))?;
    check_lines(&input.lines)?;
    check_unique(&input.lines)?;
    let notes = notes(input.notes.as_deref())?;
    let user = access.employee.user_id;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (name, tax_id, email, address, postal_code, city, billing_mode, billing_day, active): CustomerRow =
        sqlx::query_as(&sql(
            "SELECT name,tax_id,email,address,postal_code,city,CAST(billing_mode AS CHAR),billing_day,active
             FROM {prefix}customer WHERE id=? LOCK IN SHARE MODE",
        ))
        .bind(input.customer_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    if !active {
        return Err(AppError::Unprocessable {
            code: "INVALID_CUSTOMER",
            message: "Select an active customer".into(),
        });
    }
    super::validate_points(
        &mut tx,
        input.origin_pickup_point_id,
        input.destination_pickup_point_id,
    )
    .await?;
    let (id, number) = insert_numbered(
        &mut tx,
        Numbered {
            prefix: "M-",
            customer_id: input.customer_id,
            channel: input.channel.as_str(),
            handled_by: Some(user),
            notes: notes.as_deref(),
        },
    )
    .await?;
    if input.origin_pickup_point_id.is_some() || input.destination_pickup_point_id.is_some() {
        sqlx::query(&sql("UPDATE {prefix}customer_order SET origin_pickup_point_id=?,destination_pickup_point_id=? WHERE id=?"))
            .bind(input.origin_pickup_point_id).bind(input.destination_pickup_point_id).bind(id)
            .execute(&mut *tx).await.map_err(database_error)?;
    }
    insert_lines(&mut tx, id, &input.lines).await?;
    let shipment = store_order::register(&mut tx, user, input.customer_id, id)
        .await
        .map_err(|error| match error {
            AppError::Unprocessable {
                code: "ADDRESS_REQUIRED",
                ..
            } => AppError::Unprocessable {
                code: "ADDRESS_REQUIRED",
                message: "The customer needs an address, postal code and city".into(),
            },
            other => other,
        })?;
    sqlx::query(&sql(
        "UPDATE {prefix}customer_order SET status='in_logistics', row_version=row_version+1
         WHERE id=?",
    ))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    let order = read(&mut tx, id).await?;
    audit::record(
        &mut tx,
        user,
        "create",
        ENTITY,
        id,
        None,
        Some(json!(order)),
    )
    .await?;

    let today = Utc::now().date_naive();
    let mut lines: Vec<OrderInvoiceLine> = order
        .lines
        .iter()
        .map(|line| OrderInvoiceLine {
            description: line.product_name.clone(),
            quantity: i64::from(line.quantity),
            unit_price_cents: i64::from(line.unit_price_cents),
            tax_hundredths: hundredths(line.vat_rate),
        })
        .collect();
    lines.push(OrderInvoiceLine {
        description: format!("Shipping, tracking code {}", shipment.tracking_code),
        quantity: 1,
        unit_price_cents: i64::from(shipment.amount_cents),
        tax_hundredths: store_order::SHIPPING_VAT_HUNDREDTHS,
    });
    let invoice = billing::write_order_invoice(
        &mut tx,
        user,
        id,
        OrderInvoice {
            date: today,
            due_date: due_date(today, &billing_mode, billing_day),
            customer_name: name.clone(),
            tax_id: tax_id.unwrap_or_default(),
            address: format!(
                "{}, {} {}",
                address.unwrap_or_default(),
                postal_code.unwrap_or_default(),
                city.unwrap_or_default()
            ),
            lines,
            notes: Some(format!("Order {number}")),
        },
    )
    .await?;
    let total_cents = invoice.total_cents();
    let pdf_name = invoice.pdf_name().to_owned();
    let pdf_bytes = invoice.pdf_bytes();
    let sender: String = sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id=?"))
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    // Staged in the same transaction as the order, as the store checkout does,
    // so the event is only sent if the order is saved.
    let mut events = vec![
        state
            .events
            .stage(
                &mut *tx,
                Some(&sender),
                store_order::registered_event(&shipment),
            )
            .await?,
    ];
    events.extend(store_order::release_invoiced(&mut tx, &state.events, user, &shipment).await?);
    let document = billing::store_order_invoice(&state, tx, invoice).await?;
    for event in events {
        state.events.dispatch(event);
    }

    let invoice_emailed = match email.filter(|email| !email.trim().is_empty()) {
        Some(to) => state
            .mail
            .send_notice(OutgoingMail {
                sender,
                to: vec![to],
                subject: format!("amaSón - Invoice for your order {number}"),
                body: mail_body(&name, &number, &shipment.tracking_code, total_cents),
                attachments: vec![MailFile {
                    name: pdf_name,
                    mime_type: "application/pdf".into(),
                    bytes: pdf_bytes.to_vec(),
                }],
            })
            .await
            .is_ok(),
        None => false,
    };

    Ok((
        StatusCode::CREATED,
        Json(Placed {
            order,
            shipment,
            invoice: Invoice {
                document_id: document.id,
                name: document.name,
                total_cents,
            },
            invoice_emailed,
        }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CustomerSearch {
    q: Option<String>,
}

/// A customer to place an order for. Whoever places orders picks the
/// customer here, without needing `customers.manage`.
#[derive(Serialize)]
pub(super) struct CustomerChoice {
    id: i32,
    name: String,
    tax_id: Option<String>,
    email: Option<String>,
    /// Without address, postal code and city the order cannot ship.
    can_ship: bool,
}

const CUSTOMER_RESULTS: u32 = 20;

/// Active customers by name, or by tax ID from its start.
pub(super) async fn customers(
    State(state): State<AppState>,
    _access: Access,
    search: Result<Query<CustomerSearch>, QueryRejection>,
) -> Result<Json<Vec<CustomerChoice>>, AppError> {
    let Query(search) = search?;
    let text = search.q.as_deref().map(str::trim).unwrap_or_default();
    if text.chars().count() > 100 {
        return Err(invalid("The search has at most 100 characters"));
    }
    let escaped = escape_like(text);
    let rows: Vec<(i32, String, Option<String>, Option<String>, bool)> =
        sqlx::query_as(&sql("SELECT id,name,tax_id,email,
           COALESCE(TRIM(address)<>'' AND postal_code IS NOT NULL AND TRIM(city)<>'',0)
         FROM {prefix}customer WHERE active=1 AND (name LIKE ? OR tax_id LIKE ?)
         ORDER BY name,id LIMIT ?"))
        .bind(format!("%{escaped}%"))
        .bind(format!("{escaped}%"))
        .bind(CUSTOMER_RESULTS)
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, tax_id, email, can_ship)| CustomerChoice {
                id,
                name,
                tax_id,
                email,
                can_ship,
            })
            .collect(),
    ))
}

/// Each product comes once, so the invoice has one line per product.
fn check_unique(lines: &[NewLine]) -> Result<(), AppError> {
    let mut products: Vec<i32> = lines.iter().map(|line| line.product_id).collect();
    products.sort_unstable();
    if products.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(invalid("Each product goes in one line"));
    }
    Ok(())
}

/// `vat_rate` is a `DECIMAL(5,2)`: 21.00 is 2100.
fn hundredths(rate: f64) -> u32 {
    (rate * 100.0).round().clamp(0.0, 10_000.0) as u32
}

/// An `immediate` customer pays on the invoice date; a `fixed_date` one on
/// their billing day, this month or the next (the last day of a shorter month).
fn due_date(today: NaiveDate, mode: &str, day: Option<u8>) -> NaiveDate {
    let Some(day) = day.filter(|_| mode == "fixed_date") else {
        return today;
    };
    let in_month = |first: NaiveDate| {
        let last = (first + Months::new(1)).pred_opt().unwrap_or(first).day();
        first
            .with_day(u32::from(day).clamp(1, last))
            .unwrap_or(first)
    };
    let first = today.with_day(1).unwrap_or(today);
    let this_month = in_month(first);
    if this_month >= today {
        this_month
    } else {
        in_month(first + Months::new(1))
    }
}

fn mail_body(name: &str, number: &str, tracking_code: &str, total_cents: i64) -> String {
    format!(
        "Hello {name},\n\n\
         Thank you for your order {number}. Attached is its invoice, for a total of {}.{:02} EUR.\n\n\
         Your order is on its way to our logistics team. You can follow it with the tracking code {tracking_code}.\n\n\
         amaSón",
        total_cents / 100,
        total_cents % 100
    )
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidRequest(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn the_due_date_follows_the_billing_mode() {
        let today = date(2026, 12, 17);
        assert_eq!(due_date(today, "immediate", None), today);
        assert_eq!(due_date(today, "fixed_date", Some(20)), date(2026, 12, 20));
        assert_eq!(due_date(today, "fixed_date", Some(17)), today);
        assert_eq!(due_date(today, "fixed_date", Some(5)), date(2027, 1, 5));
        assert_eq!(
            due_date(date(2027, 1, 31), "fixed_date", Some(30)),
            date(2027, 2, 28)
        );
    }

    #[test]
    fn rates_become_hundredths() {
        assert_eq!(hundredths(21.0), 2100);
        assert_eq!(hundredths(5.5), 550);
        assert_eq!(hundredths(4.0), 400);
    }

    #[test]
    fn each_product_comes_once() {
        let line = |product_id| NewLine {
            product_id,
            quantity: 1,
        };
        assert!(check_unique(&[line(1), line(2)]).is_ok());
        assert!(check_unique(&[line(1), line(1)]).is_err());
    }

    #[test]
    fn the_mail_names_the_order_and_its_total() {
        let body = mail_body("Ana", "M-1", "AMS1", 4538);
        assert!(body.contains("order M-1"));
        assert!(body.contains("45.38 EUR"));
        assert!(body.contains("AMS1"));
    }
}
