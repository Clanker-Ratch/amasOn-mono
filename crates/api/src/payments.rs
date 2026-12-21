//! Redsys payment links and signed notifications for persisted payments.

use axum::extract::{DefaultBodyLimit, Form, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::MySqlConnection;
use uuid::Uuid;

use crate::{AppState, auth::EmployeeAccess, error::AppError, shipments::prepaid, tables::sql};

mod redsys;
mod store;
pub use redsys::RedsysConfig;
use redsys::{ORDER_URL, SignedForm};

const REFERENCE_ATTEMPTS: u8 = 3;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/invoices/{id}/payment-link", post(invoice_link))
        .route(
            "/api/v1/store/orders/{id}/payment-link",
            post(store::payment_link),
        )
        .route(
            "/api/v1/payments/redsys/checkout/{reference}",
            get(checkout),
        )
        .route("/api/v1/payments/redsys/notification", post(notification))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

#[derive(Serialize)]
struct PaymentLink {
    url: String,
}

enum PaymentTarget {
    Invoice(i32),
    Order(i32),
}

async fn invoice_link(
    State(state): State<AppState>,
    employee: EmployeeAccess,
    path: Result<Path<i32>, axum::extract::rejection::PathRejection>,
) -> Result<Json<PaymentLink>, AppError> {
    let Path(id) = path?;
    // The specification grants links to Administration, which includes sales
    // and accounting.
    let allowed: bool = sqlx::query_scalar(&sql("SELECT EXISTS(SELECT 1 FROM {prefix}app_user u
         LEFT JOIN {prefix}department d ON u.department_id = d.id
         WHERE u.id = ? AND u.active = 1 AND
         (u.type = 'admin' OR (u.type = 'employee' AND d.name = 'Administración')))"))
    .bind(employee.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    if !allowed {
        return Err(AppError::Forbidden);
    }

    let config = configured(&state)?;
    let mut transaction = state.database.begin().await.map_err(database_error)?;
    let reference = prepare_invoice(&mut transaction, id, employee.user_id).await?;
    transaction.commit().await.map_err(database_error)?;
    Ok(Json(PaymentLink {
        url: config.checkout_url(&reference),
    }))
}

async fn prepare_invoice(
    transaction: &mut MySqlConnection,
    id: i32,
    employee_id: i32,
) -> Result<String, AppError> {
    let (total, voided, installments): (i32, bool, i8) = sqlx::query_as(&sql(
        "SELECT total_cents, voided, installments FROM {prefix}invoice WHERE id = ? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Invoice"))?;
    if voided {
        return Err(invoice_conflict("A voided invoice cannot be paid"));
    }

    // Lock the invoice first so concurrent requests reuse the same order number.
    let payments: Vec<(i8, i32, bool, Option<String>)> = sqlx::query_as(&sql(
        "SELECT installment_number, amount_cents, status = 'collected',
         CASE WHEN method = 'redsys' THEN redsys_reference END
         FROM {prefix}payment WHERE invoice_id = ? AND status IN ('pending', 'collected')
         FOR UPDATE",
    ))
    .bind(id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(database_error)?;

    let collected: i64 = payments
        .iter()
        .filter(|(_, _, collected, _)| *collected)
        .map(|(_, amount, _, _)| i64::from(*amount))
        .sum();
    let remaining = i32::try_from(i64::from(total) - collected)
        .ok()
        .filter(|remaining| *remaining > 0)
        .ok_or_else(|| invoice_conflict("The invoice has no outstanding balance"))?;

    if let Some((_, amount, _, reference)) = payments.iter().find(|row| !row.2) {
        let reference = reference
            .as_ref()
            .filter(|reference| redsys::valid_reference(reference) && *amount == remaining)
            .ok_or_else(|| invoice_conflict("A payment is already pending for the invoice"))?;
        return Ok(reference.clone());
    }

    let installment = (1..=installments)
        .find(|installment| payments.iter().all(|payment| payment.0 != *installment))
        .ok_or_else(|| invoice_conflict("The invoice has no free payment instalment"))?;
    create_payment(
        transaction,
        PaymentTarget::Invoice(id),
        remaining,
        installment,
        Some(employee_id),
    )
    .await
}

async fn create_payment(
    transaction: &mut MySqlConnection,
    target: PaymentTarget,
    amount: i32,
    installment: i8,
    recorded_by: Option<i32>,
) -> Result<String, AppError> {
    let (column, target_id) = match target {
        PaymentTarget::Invoice(id) => ("invoice_id", id),
        PaymentTarget::Order(id) => ("order_id", id),
    };
    let insert = sql(&format!(
        "INSERT INTO {{prefix}}payment
         ({column}, amount_cents, method, installment_number, redsys_reference, recorded_by)
         VALUES (?, ?, 'redsys', ?, ?, ?)"
    ));
    for _ in 0..REFERENCE_ATTEMPTS {
        // The test terminal accepts 12 characters with four initial digits.
        let reference = (100_000_000_000 + Uuid::new_v4().as_u128() % 900_000_000_000).to_string();
        let result = sqlx::query(&insert)
            .bind(target_id)
            .bind(amount)
            .bind(installment)
            .bind(&reference)
            .bind(recorded_by)
            .execute(&mut *transaction)
            .await;
        match result {
            Ok(_) => return Ok(reference),
            Err(error)
                if error.as_database_error().is_some_and(|error| {
                    error.is_unique_violation()
                        && error.message().contains("uq_payment_redsys_reference")
                }) => {}
            Err(error) => return Err(database_error(error)),
        }
    }

    Err(AppError::Unavailable {
        code: "REDSYS_REFERENCE_UNAVAILABLE",
        message: "Could not allocate a Redsys reference. Try again",
    })
}

#[derive(Deserialize)]
struct Checkout {
    proof: String,
}

async fn checkout(
    State(state): State<AppState>,
    Path(reference): Path<String>,
    query: Result<Query<Checkout>, axum::extract::rejection::QueryRejection>,
) -> Result<([(header::HeaderName, &'static str); 3], Html<String>), AppError> {
    let Query(query) = query?;
    let config = configured(&state)?;
    if !config.valid_proof(&reference, &query.proof) {
        return Err(AppError::NotFound("Payment link"));
    }
    let (payment_id, amount, is_order): (i32, i32, bool) = sqlx::query_as(&sql(
        "SELECT id, amount_cents, invoice_id IS NULL AND shipment_id IS NULL FROM {prefix}payment
         WHERE redsys_reference = ? AND method = 'redsys' AND status = 'pending'",
    ))
    .bind(&reference)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Payment link"))?;

    if is_order {
        store::check_checkout(&state, payment_id).await?;
    }
    let form = config.order(&reference, amount)?;
    let page = format!(
        r#"<!doctype html><html lang="es"><meta charset="utf-8"><title>Pago con Redsys</title>
        <form action="{ORDER_URL}" method="post">
        <input type="hidden" name="Ds_SignatureVersion" value="{version}">
        <input type="hidden" name="Ds_MerchantParameters" value="{parameters}">
        <input type="hidden" name="Ds_Signature" value="{signature}">
        <button type="submit">Continuar a Redsys</button></form></html>"#,
        version = form.version,
        parameters = form.parameters,
        signature = form.signature,
    );
    Ok((
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; form-action https://sis-t.redsys.es:25443; frame-ancestors 'none'; base-uri 'none'",
            ),
        ],
        Html(page),
    ))
}

async fn notification(
    State(state): State<AppState>,
    form: Result<Form<SignedForm>, axum::extract::rejection::FormRejection>,
) -> Result<StatusCode, AppError> {
    let Form(form) = form.map_err(|_| redsys::invalid_notification())?;
    let notify = configured(&state)?.notification(&form)?;
    // Older schemas still handle invoice and shipment notifications. The
    // new order columns are only read for an order payment.
    let (payment_id, is_order): (i32, bool) = sqlx::query_as(&sql(
        "SELECT id, invoice_id IS NULL AND shipment_id IS NULL FROM {prefix}payment
         WHERE redsys_reference = ? AND method = 'redsys'",
    ))
    .bind(&notify.reference)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Redsys payment"))?;
    let order_id = if is_order {
        Some(store::order_id(&state, payment_id).await?)
    } else {
        None
    };
    let mut transaction = state.database.begin().await.map_err(database_error)?;
    let order = if let Some(id) = order_id {
        Some(store::lock_order(&mut transaction, id).await?)
    } else {
        None
    };
    let mut paid_shipment = None;
    let mut paid_order = None;
    let (amount, status, shipment): (i32, String, Option<i32>) = sqlx::query_as(&sql(
        "SELECT amount_cents, status, shipment_id FROM {prefix}payment
         WHERE id = ? FOR UPDATE",
    ))
    .bind(payment_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Redsys payment"))?;
    if amount != notify.amount_cents {
        return Err(redsys::invalid_notification());
    }
    if status == "pending" {
        sqlx::query(&sql(
            "UPDATE {prefix}payment SET status = ?,
             paid_at = CASE WHEN ? THEN UTC_TIMESTAMP() ELSE NULL END WHERE id = ?",
        ))
        .bind(if notify.collected {
            "collected"
        } else {
            "failed"
        })
        .bind(notify.collected)
        .bind(payment_id)
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        // A collected prepaid shipment payment moves the shipment to `paid`.
        if let Some(shipment_id) = shipment.filter(|_| notify.collected)
            && prepaid::mark_paid(&mut transaction, shipment_id).await?
        {
            paid_shipment = Some(
                state
                    .events
                    .stage(&mut *transaction, None, prepaid::paid_event(shipment_id))
                    .await?,
            );
        }
        if let Some(order) = order {
            if notify.collected {
                paid_order =
                    store::confirm_order(&mut transaction, order, payment_id, amount).await?;
            } else {
                store::decline_order(&mut transaction, order).await?;
            }
        }
    }
    transaction.commit().await.map_err(database_error)?;
    if let Some(event) = paid_shipment {
        state.events.dispatch(event);
    }
    if let Some(event) = paid_order {
        state.events.dispatch(event);
    }
    Ok(StatusCode::OK)
}

/// Page that sends the customer to Redsys for the payment with `reference`.
pub(crate) fn checkout_url(state: &AppState, reference: &str) -> Result<String, AppError> {
    Ok(configured(state)?.checkout_url(reference))
}

fn configured(state: &AppState) -> Result<&RedsysConfig, AppError> {
    state.redsys.as_deref().ok_or(AppError::Unavailable {
        code: "REDSYS_UNAVAILABLE",
        message: "Redsys sandbox is not configured",
    })
}

fn invoice_conflict(message: &'static str) -> AppError {
    AppError::Conflict {
        code: "INVOICE_NOT_PAYABLE",
        message,
    }
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Could not save or read a payment".into())
}
