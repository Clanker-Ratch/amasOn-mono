//! The customer's own details. The email is the login and the tax ID
//! identifies the customer in billing, so neither changes here.

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{HeaderName, header},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::database_error;
use crate::{AppState, audit, auth::CustomerAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/account/profile", get(read).put(save))
}

#[derive(Serialize)]
struct Profile {
    email: String,
    name: String,
    last_name: Option<String>,
    phone: Option<String>,
    tax_id: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    name: String,
    last_name: Option<String>,
    phone: Option<String>,
}

/// The name the customer record holds, as registration writes it.
fn full_name(name: &str, last_name: Option<&str>) -> String {
    match last_name {
        Some(last_name) => format!("{name} {last_name}"),
        None => name.to_owned(),
    }
}

/// The trimmed details, with the limits of registration. A blank optional
/// field is no value.
fn valid(changes: &Changes) -> Option<(&str, Option<&str>, Option<&str>)> {
    let fits = |value: &str, max: usize| {
        value.chars().count() <= max && !value.chars().any(char::is_control)
    };
    fn optional(value: &Option<String>) -> Option<&str> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }
    let name = changes.name.trim();
    let last_name = optional(&changes.last_name);
    let phone = optional(&changes.phone);
    let ok = !name.is_empty()
        && fits(name, 80)
        && last_name.is_none_or(|value| fits(value, 120))
        && phone.is_none_or(|value| fits(value, 20))
        && fits(&full_name(name, last_name), 150);
    ok.then_some((name, last_name, phone))
}

const PROFILE: &str = "SELECT u.email, u.name, u.last_name, u.phone, c.tax_id,
        CAST(c.type AS CHAR) AS kind
    FROM {prefix}app_user u JOIN {prefix}customer c ON c.user_id = u.id
    WHERE u.id = ? AND c.id = ?";

/// The columns of [`PROFILE`], in order.
type Row = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
);

impl From<Row> for Profile {
    fn from((email, name, last_name, phone, tax_id, kind): Row) -> Self {
        Self {
            email,
            name,
            last_name,
            phone,
            tax_id,
            kind,
        }
    }
}

type NoStore = [(HeaderName, &'static str); 1];
const NO_STORE: NoStore = [(header::CACHE_CONTROL, "private, no-store")];

async fn read(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<(NoStore, Json<Profile>), AppError> {
    let row: Row = sqlx::query_as(&sql(PROFILE))
        .bind(customer.user_id)
        .bind(customer.customer_id)
        .fetch_optional(&state.database)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Customer"))?;
    Ok((NO_STORE, Json(row.into())))
}

async fn save(
    State(state): State<AppState>,
    customer: CustomerAccess,
    body: Result<Json<Changes>, JsonRejection>,
) -> Result<(NoStore, Json<Profile>), AppError> {
    let invalid = || AppError::InvalidRequest("Invalid customer details".into());
    let Json(changes) = body.map_err(|_| invalid())?;
    let (name, last_name, phone) = valid(&changes).ok_or_else(invalid)?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let row: Row = sqlx::query_as(&sql(&format!("{PROFILE} FOR UPDATE")))
        .bind(customer.user_id)
        .bind(customer.customer_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(AppError::NotFound("Customer"))?;
    let before = Profile::from(row);
    sqlx::query(&sql(
        "UPDATE {prefix}app_user SET name = ?, last_name = ?, phone = ?, updated_at = UTC_TIMESTAMP()
         WHERE id = ?",
    ))
    .bind(name)
    .bind(last_name)
    .bind(phone)
    .bind(customer.user_id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    // Invoices use the customer's name. It follows the account's name unless
    // administration wrote another one, such as a company's legal name.
    sqlx::query(&sql(
        "UPDATE {prefix}customer SET name = IF(name = ?, ?, name), phone = ?,
         row_version = row_version + 1 WHERE id = ?",
    ))
    .bind(full_name(&before.name, before.last_name.as_deref()))
    .bind(full_name(name, last_name))
    .bind(phone)
    .bind(customer.customer_id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    audit::record(
        &mut tx,
        customer.user_id,
        "update",
        "customer",
        customer.customer_id,
        Some(json!({"name": before.name, "last_name": before.last_name, "phone": before.phone})),
        Some(json!({"name": name, "last_name": last_name, "phone": phone})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok((
        NO_STORE,
        Json(Profile {
            name: name.into(),
            last_name: last_name.map(Into::into),
            phone: phone.map(Into::into),
            ..before
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(name: &str, last_name: Option<&str>, phone: Option<&str>) -> Changes {
        Changes {
            name: name.into(),
            last_name: last_name.map(Into::into),
            phone: phone.map(Into::into),
        }
    }

    #[test]
    fn details_are_trimmed_and_blank_optional_fields_are_no_value() {
        assert_eq!(
            valid(&changes(" Ana ", Some("  "), Some(" 600173123 "))),
            Some(("Ana", None, Some("600173123")))
        );
    }

    #[test]
    fn details_keep_the_limits_of_registration() {
        let long = "x".repeat(81);
        assert_eq!(valid(&changes(" ", None, None)), None);
        assert_eq!(valid(&changes(&long, None, None)), None);
        assert_eq!(valid(&changes("Ana\nLopez", None, None)), None);
        assert_eq!(valid(&changes("Ana", None, Some(&"1".repeat(21)))), None);
        // Each part fits, but not the name of the customer record.
        assert_eq!(
            valid(&changes(&"a".repeat(80), Some(&"b".repeat(70)), None)),
            None
        );
    }
}
