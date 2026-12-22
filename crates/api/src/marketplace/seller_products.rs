//! The seller's own products (MKT-03): a seller lists, publishes and edits
//! them from its panel (specification, "Marketplace and collaborators").
//!
//! The seller is always the caller's own collaborator, never one the client
//! names, so a seller only ever reaches its own products. Publishing and
//! editing need an agreement in force; the database triggers enforce the same
//! rule, and the trigger on `order_line` keeps each sale's agreement and so its
//! commission.

use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State, rejection::JsonRejection},
    http::{StatusCode, request::Parts},
    routing::{get, patch},
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use sqlx::{MySql, MySqlExecutor, Transaction};

use crate::{
    AppState, audit, auth::access_user_id, error::AppError, store::seller_in_force, tables::sql,
};

/// Column sizes of `product` in docs/data-model.md.
/// The Spanish VAT rates a product can have (PO, December 18, 2026):
/// general, reduced, super-reduced and exempt.
const VAT_RATES: [f64; 4] = [21.0, 10.0, 4.0, 0.0];

const REFERENCE_MAX: usize = 40;
const NAME_MAX: usize = 150;
/// `description` is a TEXT column: 65,535 bytes.
const DESCRIPTION_MAX_BYTES: usize = 65_535;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/seller/products", get(list).post(create))
        .route("/api/v1/seller/products/{id}", patch(edit))
}

/// The active collaborator whose user is the caller. Its user can be a
/// customer account (a customer that became a collaborator) or a collaborator
/// account; anyone else gets 403.
pub(super) struct SellerAccess {
    pub(super) user_id: i32,
    pub(super) collaborator_id: i32,
}

impl FromRequestParts<AppState> for SellerAccess {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let user_id = access_user_id(&parts.headers, state)?;
        let collaborator_id: Option<i32> =
            sqlx::query_scalar(&sql("SELECT c.id FROM {prefix}collaborator c
             JOIN {prefix}app_user u ON u.id = c.user_id
             WHERE c.user_id = ? AND c.active = 1 AND u.active = 1
               AND u.type IN ('customer', 'collaborator')"))
            .bind(user_id)
            .fetch_optional(&state.database)
            .await
            .map_err(database_error)?;
        Ok(Self {
            user_id,
            collaborator_id: collaborator_id.ok_or(AppError::Forbidden)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct SellerProduct {
    id: i32,
    reference: String,
    name: String,
    description: Option<String>,
    price_cents: i32,
    vat_rate: f64,
    weight_g: Option<i32>,
    length_cm: Option<i16>,
    width_cm: Option<i16>,
    height_cm: Option<i16>,
    stock: Option<i32>,
    active: bool,
}

type ProductRow = (
    i32,
    String,
    String,
    Option<String>,
    i32,
    f64,
    Option<i32>,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    Option<i32>,
    bool,
);

impl From<ProductRow> for SellerProduct {
    fn from(row: ProductRow) -> Self {
        let (
            id,
            reference,
            name,
            description,
            price_cents,
            vat_rate,
            weight_g,
            length_cm,
            width_cm,
            height_cm,
            stock,
            active,
        ) = row;
        Self {
            id,
            reference,
            name,
            description,
            price_cents,
            vat_rate,
            weight_g,
            length_cm,
            width_cm,
            height_cm,
            stock,
            active,
        }
    }
}

const PRODUCT_SELECT: &str = "SELECT id, reference, name, description, price_cents,
        CAST(vat_rate AS DOUBLE), weight_g, length_cm, width_cm, height_cm, stock, active = 1
    FROM {prefix}product WHERE collaborator_id = ?";

/// The fields a seller writes. `price_cents` is required because a seller's
/// product must have a price (`product_chk5`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewProduct {
    reference: String,
    name: String,
    description: Option<String>,
    price_cents: i64,
    vat_rate: Option<f64>,
    weight_g: Option<i64>,
    length_cm: Option<i64>,
    width_cm: Option<i64>,
    height_cm: Option<i64>,
    stock: Option<i64>,
}

/// Only the fields sent change. `null` clears an optional one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProductPatch {
    reference: Option<String>,
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    description: Option<Option<String>>,
    price_cents: Option<i64>,
    vat_rate: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    weight_g: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    length_cm: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    width_cm: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    height_cm: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    stock: Option<Option<i64>>,
    active: Option<bool>,
}

/// Tells a field sent as `null` (`Some(None)`) from one left out (`None`).
fn present<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// What is written to the columns, checked against their sizes and checks.
#[derive(Debug, PartialEq)]
struct Fields {
    reference: String,
    name: String,
    description: Option<String>,
    price_cents: i32,
    vat_rate: f64,
    weight_g: Option<i32>,
    length_cm: Option<i16>,
    width_cm: Option<i16>,
    height_cm: Option<i16>,
    stock: Option<i32>,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidRequest(message.into())
}

fn conflict(code: &'static str, message: &'static str) -> AppError {
    AppError::Conflict { code, message }
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Seller product database operation failed".into())
}

fn no_agreement() -> AppError {
    conflict(
        "NO_AGREEMENT_IN_FORCE",
        "Only a seller with an agreement in force can publish or edit products",
    )
}

/// A unique reference taken, or a trigger that found the agreement no longer
/// in force between our check and the write.
fn write_error(error: sqlx::Error) -> AppError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => conflict(
            "REFERENCE_TAKEN",
            "Another product already has this reference",
        ),
        Some(db) if db.code().as_deref() == Some("45000") => no_agreement(),
        _ => database_error(error),
    }
}

fn required_text(text: &str, max: usize, name: &str) -> Result<String, AppError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid(format!("{name} is required")));
    }
    if text.chars().count() > max {
        return Err(invalid(format!("{name} is at most {max} characters")));
    }
    Ok(text.to_owned())
}

fn count(value: Option<i64>, min: i64, message: &str) -> Result<Option<i32>, AppError> {
    value
        .map(|number| {
            i32::try_from(number)
                .ok()
                .filter(|&number| i64::from(number) >= min)
                .ok_or_else(|| invalid(message))
        })
        .transpose()
}

fn dimension(value: Option<i64>) -> Result<Option<i16>, AppError> {
    value
        .map(|number| {
            i16::try_from(number)
                .ok()
                .filter(|&number| number > 0)
                .ok_or_else(|| invalid("Dimensions must be whole centimetres between 1 and 32767"))
        })
        .transpose()
}

impl Fields {
    fn validate(input: NewProduct) -> Result<Self, AppError> {
        let description = input
            .description
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        if description
            .as_ref()
            .is_some_and(|text| text.len() > DESCRIPTION_MAX_BYTES)
        {
            return Err(invalid("The description is too long"));
        }
        let vat_rate = input.vat_rate.unwrap_or(21.0);
        if !VAT_RATES.contains(&vat_rate) {
            return Err(invalid(
                "The VAT rate is one of the Spanish rates: 21, 10, 4 or 0",
            ));
        }
        Ok(Self {
            reference: required_text(&input.reference, REFERENCE_MAX, "The reference")?,
            name: required_text(&input.name, NAME_MAX, "The name")?,
            description,
            price_cents: count(
                Some(input.price_cents),
                0,
                "The price is a whole number of cents, 0 or more",
            )?
            .unwrap_or_default(),
            vat_rate,
            weight_g: count(
                input.weight_g,
                1,
                "The weight is a whole number of grams, more than 0",
            )?,
            length_cm: dimension(input.length_cm)?,
            width_cm: dimension(input.width_cm)?,
            height_cm: dimension(input.height_cm)?,
            stock: count(input.stock, 0, "The stock is a whole number, 0 or more")?,
        })
    }

    /// The product as it would be after the patch, checked as a whole.
    fn patched(current: &SellerProduct, patch: ProductPatch) -> Result<Self, AppError> {
        Self::validate(NewProduct {
            reference: patch.reference.unwrap_or_else(|| current.reference.clone()),
            name: patch.name.unwrap_or_else(|| current.name.clone()),
            description: patch
                .description
                .unwrap_or_else(|| current.description.clone()),
            price_cents: patch
                .price_cents
                .unwrap_or_else(|| current.price_cents.into()),
            vat_rate: Some(patch.vat_rate.unwrap_or(current.vat_rate)),
            weight_g: patch
                .weight_g
                .unwrap_or_else(|| current.weight_g.map(Into::into)),
            length_cm: patch
                .length_cm
                .unwrap_or_else(|| current.length_cm.map(Into::into)),
            width_cm: patch
                .width_cm
                .unwrap_or_else(|| current.width_cm.map(Into::into)),
            height_cm: patch
                .height_cm
                .unwrap_or_else(|| current.height_cm.map(Into::into)),
            stock: patch.stock.unwrap_or_else(|| current.stock.map(Into::into)),
        })
    }
}

/// Whether the caller's agreement is in force today (UTC), as the database
/// decides it for the store and its triggers.
async fn in_force(
    executor: impl MySqlExecutor<'_>,
    collaborator_id: i32,
) -> Result<bool, AppError> {
    sqlx::query_scalar(&sql(&format!(
        "SELECT {} FROM {{prefix}}collaborator c WHERE c.id = ?",
        seller_in_force!()
    )))
    .bind(collaborator_id)
    .fetch_one(executor)
    .await
    .map_err(database_error)
}

/// Every product of the seller, on sale or not, by name.
async fn list(
    State(state): State<AppState>,
    seller: SellerAccess,
) -> Result<Json<Vec<SellerProduct>>, AppError> {
    let rows: Vec<ProductRow> =
        sqlx::query_as(&format!("{} ORDER BY name, id", sql(PRODUCT_SELECT)))
            .bind(seller.collaborator_id)
            .fetch_all(&state.database)
            .await
            .map_err(database_error)?;
    Ok(Json(rows.into_iter().map(SellerProduct::from).collect()))
}

async fn create(
    State(state): State<AppState>,
    seller: SellerAccess,
    body: Result<Json<NewProduct>, JsonRejection>,
) -> Result<(StatusCode, Json<SellerProduct>), AppError> {
    let Json(input) = body.map_err(|_| invalid("Invalid product"))?;
    let fields = Fields::validate(input)?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    if !in_force(&mut *tx, seller.collaborator_id).await? {
        return Err(no_agreement());
    }
    let result = sqlx::query(&sql(
        "INSERT INTO {prefix}product
           (collaborator_id, reference, name, description, is_own, price_cents, vat_rate, weight_g, length_cm, width_cm, height_cm, stock, active)
         VALUES (?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, 1)",
    ))
    .bind(seller.collaborator_id)
    .bind(&fields.reference)
    .bind(&fields.name)
    .bind(&fields.description)
    .bind(fields.price_cents)
    .bind(fields.vat_rate)
    .bind(fields.weight_g)
    .bind(fields.length_cm)
    .bind(fields.width_cm)
    .bind(fields.height_cm)
    .bind(fields.stock)
    .execute(&mut *tx)
    .await
    .map_err(write_error)?;
    let id = i32::try_from(result.last_insert_id())
        .map_err(|_| AppError::Internal("Invalid inserted ID".into()))?;
    let product = lock(&mut tx, seller.collaborator_id, id).await?;
    audit::record(
        &mut tx,
        seller.user_id,
        "create",
        "product",
        id,
        None,
        Some(json!(product)),
    )
    .await?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(product)))
}

async fn edit(
    State(state): State<AppState>,
    seller: SellerAccess,
    Path(id): Path<i32>,
    body: Result<Json<ProductPatch>, JsonRejection>,
) -> Result<Json<SellerProduct>, AppError> {
    let Json(patch) = body.map_err(|_| invalid("Invalid product update"))?;
    let only_withdraws = patch.active == Some(false) && !patch.changes_fields();
    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Another seller's product is the same as an unknown one: 404.
    let before = lock(&mut tx, seller.collaborator_id, id).await?;
    let active = match patch.active {
        // Administration may have taken it off the marketplace, and the
        // database does not record who did: only it can bring it back.
        Some(true) if !before.active => {
            return Err(conflict(
                "PRODUCT_INACTIVE",
                "A product off the marketplace cannot be put back on sale by its seller",
            ));
        }
        Some(active) => active,
        None => before.active,
    };
    // Taking a product off sale is always allowed; anything else needs an
    // agreement in force.
    if !only_withdraws && !in_force(&mut *tx, seller.collaborator_id).await? {
        return Err(no_agreement());
    }
    let fields = Fields::patched(&before, patch)?;
    sqlx::query(&sql("UPDATE {prefix}product
         SET reference = ?, name = ?, description = ?, price_cents = ?, vat_rate = ?,
             weight_g = ?, length_cm = ?, width_cm = ?, height_cm = ?, stock = ?, active = ?, row_version = row_version + 1
         WHERE id = ? AND collaborator_id = ?"))
    .bind(&fields.reference)
    .bind(&fields.name)
    .bind(&fields.description)
    .bind(fields.price_cents)
    .bind(fields.vat_rate)
    .bind(fields.weight_g)
    .bind(fields.length_cm)
    .bind(fields.width_cm)
    .bind(fields.height_cm)
    .bind(fields.stock)
    .bind(active)
    .bind(id)
    .bind(seller.collaborator_id)
    .execute(&mut *tx)
    .await
    .map_err(write_error)?;
    let after = lock(&mut tx, seller.collaborator_id, id).await?;
    if after != before {
        audit::record(
            &mut tx,
            seller.user_id,
            "update",
            "product",
            id,
            Some(json!(before)),
            Some(json!(after)),
        )
        .await?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(after))
}

impl ProductPatch {
    /// Whether it changes anything besides `active`.
    fn changes_fields(&self) -> bool {
        self.reference.is_some()
            || self.name.is_some()
            || self.description.is_some()
            || self.price_cents.is_some()
            || self.vat_rate.is_some()
            || self.weight_g.is_some()
            || self.length_cm.is_some()
            || self.width_cm.is_some()
            || self.height_cm.is_some()
            || self.stock.is_some()
    }
}

async fn lock(
    tx: &mut Transaction<'_, MySql>,
    collaborator_id: i32,
    id: i32,
) -> Result<SellerProduct, AppError> {
    let row: Option<ProductRow> =
        sqlx::query_as(&format!("{} AND id = ? FOR UPDATE", sql(PRODUCT_SELECT)))
            .bind(collaborator_id)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(database_error)?;
    row.map(SellerProduct::from)
        .ok_or(AppError::NotFound("Product"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(body: serde_json::Value) -> NewProduct {
        serde_json::from_value(body).unwrap()
    }

    #[test]
    fn a_new_product_is_trimmed_and_gets_the_general_vat_rate() {
        let fields = Fields::validate(input(json!({
            "reference": " SOL-1 ", "name": " Gafas ", "description": "  ", "price_cents": 2500
        })))
        .unwrap();
        assert_eq!(fields.reference, "SOL-1");
        assert_eq!(fields.name, "Gafas");
        assert_eq!(fields.description, None);
        assert_eq!(fields.vat_rate, 21.0);
    }

    #[test]
    fn values_the_columns_cannot_hold_are_refused() {
        for body in [
            json!({"reference": "", "name": "A", "price_cents": 1}),
            json!({"reference": "R".repeat(41), "name": "A", "price_cents": 1}),
            json!({"reference": "R", "name": "A", "price_cents": -1}),
            json!({"reference": "R", "name": "A", "price_cents": 3_000_000_000_i64}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "vat_rate": 10.005}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "vat_rate": 101}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "vat_rate": 7}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "vat_rate": 5.5}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "weight_g": 0}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "length_cm": 0}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "width_cm": 32768}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "height_cm": -1}),
            json!({"reference": "R", "name": "A", "price_cents": 1, "stock": -1}),
        ] {
            assert!(Fields::validate(input(body.clone())).is_err(), "{body}");
        }
    }

    #[test]
    fn a_patch_tells_null_from_missing() {
        let patch: ProductPatch = serde_json::from_value(
            json!({"description": null, "stock": 3, "length_cm": null, "height_cm": 6}),
        )
        .unwrap();
        assert_eq!(patch.description, Some(None));
        assert_eq!(patch.weight_g, None);
        let current = SellerProduct {
            id: 1,
            reference: "R".into(),
            name: "A".into(),
            description: Some("Old".into()),
            price_cents: 100,
            vat_rate: 10.0,
            weight_g: Some(200),
            length_cm: Some(20),
            width_cm: Some(10),
            height_cm: Some(5),
            stock: None,
            active: true,
        };
        let fields = Fields::patched(&current, patch).unwrap();
        assert_eq!(fields.description, None);
        assert_eq!(fields.weight_g, Some(200));
        assert_eq!(fields.length_cm, None);
        assert_eq!(fields.width_cm, Some(10));
        assert_eq!(fields.height_cm, Some(6));
        assert_eq!(fields.stock, Some(3));
        assert_eq!(fields.vat_rate, 10.0);
    }
}
