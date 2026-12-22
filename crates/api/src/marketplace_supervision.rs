//! Marketplace supervision by administration (MKT-03, MKT-06): see the
//! published products of every seller, take a product off the marketplace
//! and withdraw a seller's permission to sell.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State, rejection::QueryRejection},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, MySql, QueryBuilder, Row, mysql::MySqlRow};

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

/// Administration supervises the marketplace with the permission it already
/// uses for sellers and their agreements, so no new code is needed.
struct Supervise;

impl RoutePermission for Supervise {
    const CODE: &'static str = "marketplace.agreements.manage";
}

/// Longest text that fits in `sales_agreement.status_reason`.
const MAX_REASON: usize = 255;
/// Longest search text: a seller's legal name is 150 characters.
const MAX_SEARCH: usize = 150;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/marketplace/products", get(list_products))
        .route(
            "/api/v1/marketplace/products/{id}/withdraw",
            post(withdraw_product),
        )
        .route(
            "/api/v1/marketplace/sellers/{id}/withdraw",
            post(withdraw_seller),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProductFilters {
    seller_id: Option<i32>,
    /// Matches the product's name or reference, or the seller's names or tax ID.
    q: Option<String>,
    active: Option<bool>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Seller {
    id: i32,
    name: String,
    tax_id: Option<String>,
    /// Status of the seller's agreed or suspended agreement, if any.
    agreement_status: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Product {
    id: i32,
    reference: String,
    name: String,
    price_cents: Option<i32>,
    stock: Option<i32>,
    active: bool,
    seller: Seller,
}

impl FromRow<'_, MySqlRow> for Product {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            reference: row.try_get("reference")?,
            name: row.try_get("name")?,
            price_cents: row.try_get("price_cents")?,
            stock: row.try_get("stock")?,
            active: row.try_get("active")?,
            seller: Seller {
                id: row.try_get("seller_id")?,
                name: row.try_get("seller_name")?,
                tax_id: row.try_get("seller_tax_id")?,
                agreement_status: row.try_get("agreement_status")?,
            },
        })
    }
}

// The unique key on `current_key` keeps at most one agreed or suspended
// agreement per seller, so the join never repeats a product.
const PRODUCT_SELECT: &str = "SELECT p.id, p.reference, p.name, p.price_cents, p.stock, p.active,
        c.id AS seller_id, COALESCE(c.trade_name, c.legal_name) AS seller_name,
        c.tax_id AS seller_tax_id, CAST(a.status AS CHAR) AS agreement_status
    FROM {prefix}product AS p
    JOIN {prefix}collaborator AS c ON c.id = p.collaborator_id
    LEFT JOIN {prefix}sales_agreement AS a
        ON a.collaborator_id = c.id AND a.status IN ('agreed', 'suspended')
    WHERE 1 = 1";

async fn list_products(
    State(state): State<AppState>,
    _caller: RequirePermission<Supervise>,
    query: Result<Query<ProductFilters>, QueryRejection>,
) -> Result<Json<Vec<Product>>, AppError> {
    let invalid = || AppError::InvalidRequest("Invalid product filters".into());
    let Query(filters) = query.map_err(|_| invalid())?;
    if filters.seller_id.is_some_and(|id| id <= 0) {
        return Err(invalid());
    }
    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if search.is_some_and(|text| text.chars().count() > MAX_SEARCH) {
        return Err(invalid());
    }

    let select = sql(PRODUCT_SELECT);
    let mut query = QueryBuilder::<MySql>::new(&select);
    if let Some(seller) = filters.seller_id {
        query.push(" AND c.id = ").push_bind(seller);
    }
    if let Some(active) = filters.active {
        query.push(" AND p.active = ").push_bind(active);
    }
    if let Some(text) = search {
        let pattern = format!("%{}%", escape_like(text));
        query.push(" AND (");
        for (index, column) in [
            "p.name",
            "p.reference",
            "c.legal_name",
            "c.trade_name",
            "c.tax_id",
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 {
                query.push(" OR ");
            }
            query.push(column).push(" LIKE ").push_bind(pattern.clone());
        }
        query.push(")");
    }
    query.push(" ORDER BY seller_name, c.id, p.name, p.id");
    let products = query
        .build_query_as::<Product>()
        .fetch_all(&state.database)
        .await
        .map_err(db_error)?;
    Ok(Json(products))
}

/// `%` and `_` in the search are literal text, not wildcards.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Withdrawal {
    reason: Option<String>,
}

impl Withdrawal {
    /// The body is optional: an empty one means no reason.
    fn reason(body: &[u8]) -> Result<Option<String>, AppError> {
        let Self { reason } = if body.iter().all(u8::is_ascii_whitespace) {
            Self::default()
        } else {
            serde_json::from_slice(body)
                .map_err(|_| AppError::InvalidRequest("Invalid withdrawal".into()))?
        };
        let reason = reason
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        if reason
            .as_deref()
            .is_some_and(|text| text.chars().count() > MAX_REASON)
        {
            return Err(AppError::InvalidRequest(format!(
                "The reason can have at most {MAX_REASON} characters"
            )));
        }
        Ok(reason)
    }
}

async fn withdraw_product(
    State(state): State<AppState>,
    caller: RequirePermission<Supervise>,
    Path(id): Path<i32>,
    body: Bytes,
) -> Result<Json<Product>, AppError> {
    let reason = Withdrawal::reason(&body)?;
    let mut tx = state.database.begin().await.map_err(db_error)?;
    let before = lock_product(&mut tx, id).await?;
    if !before.active {
        return Err(AppError::Conflict {
            code: "product_already_withdrawn",
            message: "The product is already off the marketplace",
        });
    }
    deactivate_products(&mut tx, "id", id).await?;
    let after = lock_product(&mut tx, id).await?;
    audit::record(
        &mut tx,
        caller.employee.user_id,
        "update",
        "product",
        id,
        Some(json!({"active": true})),
        Some(json!({"active": false, "reason": reason})),
    )
    .await?;
    tx.commit().await.map_err(db_error)?;
    Ok(Json(after))
}

#[derive(Serialize)]
struct SellerWithdrawal {
    seller_id: i32,
    agreement_id: i32,
    agreement_status: &'static str,
    withdrawn_product_ids: Vec<i32>,
}

/// Withdraws a seller's permission to sell: its agreement in force is
/// suspended and every product it still has on the marketplace is withdrawn.
/// A suspended agreement can be resumed later, which a terminated one cannot.
async fn withdraw_seller(
    State(state): State<AppState>,
    caller: RequirePermission<Supervise>,
    Path(seller): Path<i32>,
    body: Bytes,
) -> Result<Json<SellerWithdrawal>, AppError> {
    // Same rule as suspending an agreement (MKT-02): a reason is required.
    let reason = Withdrawal::reason(&body)?.ok_or_else(|| {
        AppError::InvalidRequest("A reason is required to withdraw a seller".into())
    })?;
    let actor = caller.employee.user_id;
    let mut tx = state.database.begin().await.map_err(db_error)?;
    let exists: Option<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}collaborator WHERE id = ? FOR UPDATE",
    ))
    .bind(seller)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_error)?;
    if exists.is_none() {
        return Err(AppError::NotFound("Seller"));
    }
    let agreement: Option<(i32, Option<String>)> =
        sqlx::query_as(&sql("SELECT id, status_reason FROM {prefix}sales_agreement
         WHERE collaborator_id = ? AND status = 'agreed' FOR UPDATE"))
        .bind(seller)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
    let Some((agreement_id, previous_reason)) = agreement else {
        return Err(AppError::Conflict {
            code: "no_agreement_in_force",
            message: "The seller has no agreement in force",
        });
    };
    sqlx::query(&sql("UPDATE {prefix}sales_agreement
         SET status = 'suspended', status_reason = ?, row_version = row_version + 1
         WHERE id = ?"))
    .bind(&reason)
    .bind(agreement_id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    audit::record(
        &mut tx,
        actor,
        "update",
        "sales_agreement",
        agreement_id,
        Some(json!({"status": "agreed", "status_reason": previous_reason})),
        Some(json!({"status": "suspended", "status_reason": reason})),
    )
    .await?;

    let products: Vec<i32> = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}product WHERE collaborator_id = ? AND active = 1
         ORDER BY id FOR UPDATE",
    ))
    .bind(seller)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_error)?;
    deactivate_products(&mut tx, "collaborator_id", seller).await?;
    for &product in &products {
        audit::record(
            &mut tx,
            actor,
            "update",
            "product",
            product,
            Some(json!({"active": true})),
            Some(json!({"active": false, "reason": reason, "sales_agreement_id": agreement_id})),
        )
        .await?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(Json(SellerWithdrawal {
        seller_id: seller,
        agreement_id,
        agreement_status: "suspended",
        withdrawn_product_ids: products,
    }))
}

async fn lock_product(tx: &mut sqlx::Transaction<'_, MySql>, id: i32) -> Result<Product, AppError> {
    // Own products (no seller) are not part of the marketplace: 404.
    sqlx::query_as(&format!("{} AND p.id = ? FOR UPDATE", sql(PRODUCT_SELECT)))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?
        .ok_or(AppError::NotFound("Product"))
}

/// `column` is one of two fixed names, never input.
async fn deactivate_products(
    tx: &mut sqlx::Transaction<'_, MySql>,
    column: &'static str,
    value: i32,
) -> Result<(), AppError> {
    sqlx::query(&sql(&format!(
        "UPDATE {{prefix}}product
         SET active = 0, row_version = row_version + 1
         WHERE {column} = ? AND collaborator_id IS NOT NULL AND active = 1"
    )))
    .bind(value)
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

fn db_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Marketplace database operation failed".into())
}

#[cfg(test)]
mod tests {
    use super::escape_like;

    #[test]
    fn a_search_never_turns_into_a_wildcard() {
        assert_eq!(escape_like("50%_off\\"), "50\\%\\_off\\\\");
        assert_eq!(escape_like("Óptica Sur"), "Óptica Sur");
    }
}
