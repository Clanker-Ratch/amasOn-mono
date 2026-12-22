//! Shipments that a company customer registers from its own systems with its
//! own account (issue 591). There is no Redsys payment: the shipment is
//! `paid` from the start and administration invoices it by the customer's
//! billing mode.

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    routing::{get, post},
};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    LABEL_COLUMNS, LabelPage, LabelRow, NewShipment, ShipmentStatus, current_user, database_error,
    label_page, register_in,
    status::{StatusUpdate, move_to},
};
use crate::{AppState, auth::CompanyAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/account/shipments", post(create))
        .route("/api/v1/account/shipments/{code}/label", get(label))
}

#[derive(Serialize)]
struct CompanyShipment {
    tracking_code: String,
    status: &'static str,
    /// The rate's price, without VAT.
    amount_cents: i32,
}

async fn create(
    State(state): State<AppState>,
    company: CompanyAccess,
    body: Result<Json<Map<String, Value>>, JsonRejection>,
) -> Result<(StatusCode, Json<CompanyShipment>), AppError> {
    let invalid = || AppError::InvalidRequest("Invalid shipment request".into());
    let Json(mut body) = body.map_err(|_| invalid())?;
    // The customer is always the caller, so a request that names one is
    // refused like any other unknown field.
    if body
        .insert("customer_id".into(), json!(company.customer_id))
        .is_some()
    {
        return Err(invalid());
    }
    let mut input: NewShipment =
        serde_json::from_value(Value::Object(body)).map_err(|_| invalid())?;
    input.trim_contacts();
    input.validate()?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let caller = current_user(&mut tx, company.user_id).await?;
    let registered = register_in(&state, &caller, &mut tx, &input, None).await?;
    let paid = ShipmentStatus::Paid;
    let events = move_to(
        &mut tx,
        &state.events,
        &caller,
        registered.id,
        &StatusUpdate::to_with_comment(paid, "Billed by invoice"),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    state.events.dispatch(registered.event);
    for event in events {
        state.events.dispatch(event);
    }
    Ok((
        StatusCode::CREATED,
        Json(CompanyShipment {
            tracking_code: registered.tracking_code,
            status: paid.value(),
            amount_cents: registered.amount_cents,
        }),
    ))
}

async fn label(
    State(state): State<AppState>,
    company: CompanyAccess,
    path: Result<Path<String>, PathRejection>,
) -> Result<LabelPage, AppError> {
    let Path(code) = path?;
    // Another customer's shipment answers as one that does not exist.
    let row: LabelRow = sqlx::query_as(&sql(&format!(
        "SELECT {LABEL_COLUMNS} FROM {{prefix}}shipment WHERE tracking_code=? AND customer_id=?"
    )))
    .bind(&code)
    .bind(company.customer_id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Shipment"))?;
    label_page(row)
}
