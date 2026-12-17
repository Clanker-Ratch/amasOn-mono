//! Customer self-registration: buying in the store and sending a parcel
//! need an account (PO, December 17), and customers log in like everyone else.

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    credentials::{acceptable_new_password, hash_password},
    error::AppError,
    tables::sql,
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/auth/register", post(register))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CustomerType {
    #[default]
    Individual,
    Company,
}

impl CustomerType {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Individual => "individual",
            Self::Company => "company",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    email: String,
    password: String,
    name: String,
    last_name: Option<String>,
    /// The customer table requires it and keeps it unique.
    tax_id: String,
    phone: Option<String>,
    #[serde(rename = "type", default)]
    kind: CustomerType,
}

#[derive(Serialize)]
struct Registered {
    user_id: i32,
    customer_id: i32,
    email: String,
}

fn invalid() -> AppError {
    AppError::InvalidRequest("Invalid registration details".into())
}

fn short_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

/// Creates the `customer` account and its customer record in one transaction.
/// It never links to a customer record that already exists, even with the same
/// tax ID: nobody has proved yet that the new account belongs to that customer.
async fn register(
    State(state): State<AppState>,
    request: Result<Json<Registration>, JsonRejection>,
) -> Result<(StatusCode, Json<Registered>), AppError> {
    let Json(request) = request.map_err(|_| invalid())?;
    let email = request.email.trim().to_ascii_lowercase();
    let name = request.name.trim();
    let last_name = request.last_name.as_deref().map(str::trim);
    let tax_id = request.tax_id.trim().to_ascii_uppercase();
    let phone = request.phone.as_deref().map(str::trim);

    let valid_email = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    });
    if !valid_email
        || email.chars().count() > 150
        || email.chars().any(|c| c.is_whitespace() || c.is_control())
        || !short_text(name, 80)
        || last_name.is_some_and(|value| !short_text(value, 120))
        || !short_text(&tax_id, 15)
        || phone.is_some_and(|value| !short_text(value, 20))
    {
        return Err(invalid());
    }
    if !acceptable_new_password(&request.password) {
        return Err(AppError::Unprocessable {
            code: "WEAK_PASSWORD",
            message: "The password needs at least 10 characters".into(),
        });
    }
    // The customer record holds the full name, the account the two parts.
    let full_name = match last_name {
        Some(last_name) => format!("{name} {last_name}"),
        None => name.to_owned(),
    };
    if full_name.chars().count() > 150 {
        return Err(invalid());
    }

    let failed = |_| AppError::Internal("Customer registration failed".into());
    let hash = hash_password(request.password).await.map_err(failed)?;
    let mut tx = state.database.begin().await.map_err(failed)?;

    let user = sqlx::query(&sql(
        "INSERT INTO {prefix}app_user
         (email, password_hash, name, last_name, phone, type, is_department_head,
          active, failed_attempts, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 'customer', 0, 1, 0, UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    ))
    .bind(&email)
    .bind(hash)
    .bind(name)
    .bind(last_name)
    .bind(phone)
    .execute(&mut *tx)
    .await
    .map_err(registration_error)?;
    let user_id = i32::try_from(user.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted user ID".into()))?;

    let customer = sqlx::query(&sql("INSERT INTO {prefix}customer
         (type, tax_id, name, email, phone, user_id, active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 1, UTC_TIMESTAMP(), UTC_TIMESTAMP())"))
    .bind(request.kind.as_str())
    .bind(&tax_id)
    .bind(&full_name)
    .bind(&email)
    .bind(phone)
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(registration_error)?;
    let customer_id = i32::try_from(customer.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted customer ID".into()))?;

    // No audit entry: the log records everyone except customers.
    tx.commit().await.map_err(failed)?;
    Ok((
        StatusCode::CREATED,
        Json(Registered {
            user_id,
            customer_id,
            email,
        }),
    ))
}

/// One answer for a repeated email and a repeated tax ID, so the endpoint does
/// not tell a stranger which of the two is already registered.
fn registration_error(error: sqlx::Error) -> AppError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        return AppError::Conflict {
            code: "ACCOUNT_ALREADY_EXISTS",
            message: "An account with these details already exists",
        };
    }
    AppError::Internal("Customer registration failed".into())
}
