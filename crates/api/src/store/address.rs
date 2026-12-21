//! The customer's own address, which a store order ships to (PUB-07). The
//! cart asks for it when it is missing or incomplete, so a new customer can
//! buy without leaving the checkout (issue 516).

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{AppState, audit, auth::CustomerAccess, error::AppError, tables::sql};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/account/address", get(read).put(save))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAddress {
    address: String,
    postal_code: String,
    city: String,
}

#[derive(Serialize, Debug, PartialEq)]
struct Address {
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
    /// Whether a store order can ship to it, with the checks of a shipment.
    complete: bool,
}

impl Address {
    fn new(address: Option<String>, postal_code: Option<String>, city: Option<String>) -> Self {
        let blank = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
        let (address, postal_code, city) = (blank(address), blank(postal_code), blank(city));
        let complete = match (&address, &postal_code, &city) {
            (Some(address), Some(postal_code), Some(city)) => {
                valid(address, postal_code, city).is_some()
            }
            _ => false,
        };
        Self {
            address,
            postal_code,
            city,
            complete,
        }
    }
}

fn text(value: &str, max: usize) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control))
        .then_some(value)
}

/// The same limits as a shipment's recipient, so a saved address never
/// fails at checkout.
fn valid<'a>(
    address: &'a str,
    postal_code: &'a str,
    city: &'a str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let postal_code = postal_code.trim();
    let postal_ok = postal_code.len() == 5 && postal_code.bytes().all(|byte| byte.is_ascii_digit());
    Some((
        text(address, 200)?,
        postal_ok.then_some(postal_code)?,
        text(city, 80)?,
    ))
}

async fn read(
    State(state): State<AppState>,
    customer: CustomerAccess,
) -> Result<Json<Address>, AppError> {
    let (address, postal_code, city) = load(&state, customer.customer_id).await?;
    Ok(Json(Address::new(address, postal_code, city)))
}

async fn save(
    State(state): State<AppState>,
    customer: CustomerAccess,
    body: Result<Json<NewAddress>, JsonRejection>,
) -> Result<Json<Address>, AppError> {
    let invalid = || AppError::InvalidRequest("Invalid address".into());
    let Json(request) = body.map_err(|_| invalid())?;
    let (address, postal_code, city) =
        valid(&request.address, &request.postal_code, &request.city).ok_or_else(invalid)?;

    let mut tx = state.database.begin().await.map_err(database_error)?;
    let before: (Option<String>, Option<String>, Option<String>) = sqlx::query_as(&sql(
        "SELECT address,postal_code,city FROM {prefix}customer WHERE id=? FOR UPDATE",
    ))
    .bind(customer.customer_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Customer"))?;
    // The coordinates belonged to the old address: a stale point on the map
    // is worse than none.
    sqlx::query(&sql(
        "UPDATE {prefix}customer SET address=?,postal_code=?,city=?,latitude=NULL,longitude=NULL,
         row_version=row_version+1 WHERE id=?",
    ))
    .bind(address)
    .bind(postal_code)
    .bind(city)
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
        Some(json!({"address": before.0, "postal_code": before.1, "city": before.2})),
        Some(json!({"address": address, "postal_code": postal_code, "city": city})),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Address::new(
        Some(address.into()),
        Some(postal_code.into()),
        Some(city.into()),
    )))
}

async fn load(
    state: &AppState,
    customer_id: i32,
) -> Result<(Option<String>, Option<String>, Option<String>), AppError> {
    sqlx::query_as(&sql(
        "SELECT address,postal_code,city FROM {prefix}customer WHERE id=?",
    ))
    .bind(customer_id)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(AppError::NotFound("Customer"))
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Customer address database operation failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_complete_only_with_the_checks_of_a_shipment() {
        let some = |value: &str| Some(value.to_string());
        assert!(Address::new(some("Calle Mayor 1"), some("29001"), some("Málaga")).complete);
        assert!(!Address::new(None, some("29001"), some("Málaga")).complete);
        assert!(!Address::new(some("  "), some("29001"), some("Málaga")).complete);
        assert!(!Address::new(some("Calle Mayor 1"), some("2900"), some("Málaga")).complete);
        assert!(!Address::new(some("Calle Mayor 1"), some("29001"), None).complete);
        assert_eq!(Address::new(some(" "), None, None).address, None);
    }

    #[test]
    fn a_new_address_is_trimmed_and_checked() {
        assert_eq!(
            valid(" Calle Mayor 1 ", " 29001 ", " Málaga "),
            Some(("Calle Mayor 1", "29001", "Málaga"))
        );
        assert_eq!(valid("", "29001", "Málaga"), None);
        assert_eq!(valid("Calle Mayor 1", "2900A", "Málaga"), None);
        assert_eq!(valid("Calle Mayor 1", "29001", &"x".repeat(81)), None);
        assert_eq!(valid(&"x".repeat(201), "29001", "Málaga"), None);
        assert_eq!(valid("Calle\nMayor", "29001", "Málaga"), None);
    }
}
