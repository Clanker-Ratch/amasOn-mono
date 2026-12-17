//! Public store catalogue (MKT-04): search and one product, read without
//! logging in.
//!
//! The store is a marketplace, so a product is for sale only while it is
//! active, has a price and its seller is active with an agreement in force.
//! The condition repeats the one of the database triggers that stop a sale,
//! so the catalogue never shows what cannot be bought.

use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{MySql, QueryBuilder};

use crate::{AppState, error::AppError, tables::sql};

mod checkout;

/// A search answers with one page: the public web has no pagination yet.
const SEARCH_LIMIT: i64 = 100;
const MAX_SEARCH_CHARS: usize = 100;

/// Whether the collaborator `c` has an agreement in force today (UTC). It is a
/// macro so that it can be joined into constant queries with `concat!`; the
/// seller panel uses it too, so both decide it the same way.
macro_rules! seller_in_force {
    () => {
        "EXISTS (
        SELECT 1 FROM {prefix}sales_agreement a
        JOIN {prefix}sales_negotiation_step s ON s.agreement_id=a.id AND s.sequence=a.accepted_sequence
        WHERE a.collaborator_id=c.id AND a.status='agreed' AND s.start_date<=UTC_DATE()
          AND (a.end_date IS NULL OR a.end_date>=UTC_DATE()))"
    };
}
pub(crate) use seller_in_force;

const PRODUCTS: &str = concat!(
    "SELECT p.id,p.reference,p.name,p.description,p.price_cents,
        CAST(p.vat_rate AS DOUBLE),COALESCE(c.trade_name,c.legal_name),
        (p.stock IS NULL OR p.stock>0)
    FROM {prefix}product p
    JOIN {prefix}collaborator c ON c.id=p.collaborator_id AND c.active=1
    WHERE p.active=1 AND p.price_cents IS NOT NULL AND ",
    seller_in_force!()
);

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/store/products", get(search))
        .route("/api/v1/store/products/{id}", get(product))
        .merge(checkout::routes())
}

/// Only what a visitor may see: never the stock number, the cost or the
/// seller's commission.
#[derive(Debug, Serialize)]
struct CatalogueProduct {
    id: i32,
    reference: String,
    name: String,
    description: Option<String>,
    price_cents: i32,
    vat_rate: f64,
    /// The seller's public name: its trade name, or its legal name.
    seller: String,
    in_stock: bool,
}

type ProductRow = (i32, String, String, Option<String>, i32, f64, String, bool);

impl From<ProductRow> for CatalogueProduct {
    fn from(row: ProductRow) -> Self {
        let (id, reference, name, description, price_cents, vat_rate, seller, in_stock) = row;
        Self {
            id,
            reference,
            name,
            description,
            price_cents,
            vat_rate,
            seller,
            in_stock,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchFilters {
    q: Option<String>,
}

async fn search(
    State(state): State<AppState>,
    filters: Result<Query<SearchFilters>, QueryRejection>,
) -> Result<Json<Vec<CatalogueProduct>>, AppError> {
    let Query(filters) = filters?;
    let mut query = QueryBuilder::new(sql(PRODUCTS));
    if let Some(text) = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
    {
        if text.chars().count() > MAX_SEARCH_CHARS {
            return Err(AppError::InvalidRequest(format!(
                "q can have at most {MAX_SEARCH_CHARS} characters"
            )));
        }
        let pattern = format!("%{}%", escape_like(text));
        query
            .push(" AND (p.name LIKE ")
            .push_bind(pattern.clone())
            .push(" OR p.description LIKE ")
            .push_bind(pattern)
            .push(")");
    }
    query
        .push(" ORDER BY p.name,p.id LIMIT ")
        .push_bind(SEARCH_LIMIT);
    fetch_products(&state, query).await.map(Json)
}

async fn product(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CatalogueProduct>, AppError> {
    // Any id that is not a product for sale, valid or not, gets the same 404.
    let id: i32 = id.parse().map_err(|_| AppError::NotFound("Product"))?;
    let mut query = QueryBuilder::new(sql(PRODUCTS));
    query.push(" AND p.id=").push_bind(id);
    fetch_products(&state, query)
        .await?
        .pop()
        .map(Json)
        .ok_or(AppError::NotFound("Product"))
}

async fn fetch_products(
    state: &AppState,
    mut query: QueryBuilder<'_, MySql>,
) -> Result<Vec<CatalogueProduct>, AppError> {
    let rows: Vec<ProductRow> = query
        .build_query_as()
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    Ok(rows.into_iter().map(CatalogueProduct::from).collect())
}

/// Makes `%`, `_` and `\` match themselves inside a `LIKE` pattern.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Store catalogue database operation failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_wildcards_match_themselves() {
        assert_eq!(escape_like("50% off_now\\"), "50\\% off\\_now\\\\");
        assert_eq!(escape_like("taza"), "taza");
    }
}
