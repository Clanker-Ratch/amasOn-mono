//! Public store catalogue (MKT-04): featured products, categories, search and
//! one product, read without logging in.
//!
//! The store is a marketplace, so a product is for sale only while it is
//! active, has a price and its seller is active with an agreement in force.
//! The condition repeats the one of the database triggers that stop a sale,
//! so the catalogue never shows what cannot be bought.
//!
//! `product` has no category or featured column, so both live in `setting`
//! (PO decision, December 17): `store.featured_products` lists product ids in
//! the order the home shows them, and each `store.category.<id>` holds
//! `<PREFIX>:<name>`. A product belongs to the category whose prefix is the
//! part of its reference before the first `-` (`MUG-1` is in `MUG`).

use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{MySql, QueryBuilder};

use crate::{AppState, error::AppError, tables::sql};

mod address;
mod checkout;
mod receipt;
pub(crate) mod reservations;

/// A search answers with one page: the public web has no pagination yet.
const SEARCH_LIMIT: i64 = 100;
const MAX_SEARCH_CHARS: usize = 100;

const FEATURED_KEY: &str = "store.featured_products";
const CATEGORY_KEY_PREFIX: &str = "store.category.";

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
        .route("/api/v1/store/featured", get(featured))
        .route("/api/v1/store/categories", get(categories))
        .merge(address::routes())
        .merge(checkout::routes())
        .merge(receipt::routes())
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
    category: Option<Category>,
    /// The seller's public name: its trade name, or its legal name.
    seller: String,
    in_stock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Category {
    id: i32,
    name: String,
    /// Only used to match references; visitors do not need it.
    #[serde(skip)]
    prefix: String,
}

type ProductRow = (i32, String, String, Option<String>, i32, f64, String, bool);

impl CatalogueProduct {
    fn new(row: ProductRow, categories: &[Category]) -> Self {
        let (id, reference, name, description, price_cents, vat_rate, seller, in_stock) = row;
        Self {
            category: category_of(&reference, categories).cloned(),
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
    category: Option<i32>,
}

async fn search(
    State(state): State<AppState>,
    filters: Result<Query<SearchFilters>, QueryRejection>,
) -> Result<Json<Vec<CatalogueProduct>>, AppError> {
    let Query(filters) = filters?;
    let categories = read_categories(&state).await?;
    let mut query = QueryBuilder::new(sql(PRODUCTS));
    if let Some(id) = filters.category {
        // An unknown category has no products, like an empty search.
        let Some(category) = categories.iter().find(|category| category.id == id) else {
            return Ok(Json(Vec::new()));
        };
        query
            .push(" AND p.reference LIKE ")
            .push_bind(format!("{}-%", escape_like(&category.prefix)));
    }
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
    fetch_products(&state, query, &categories).await.map(Json)
}

/// The featured products in the order of the setting, skipping those no
/// longer for sale.
async fn featured(State(state): State<AppState>) -> Result<Json<Vec<CatalogueProduct>>, AppError> {
    let value: Option<String> = sqlx::query_scalar(&sql(
        "SELECT setting_value FROM {prefix}setting WHERE setting_key=?",
    ))
    .bind(FEATURED_KEY)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?;
    let ids = featured_ids(value.as_deref().unwrap_or_default());
    if ids.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let categories = read_categories(&state).await?;
    let mut query = QueryBuilder::new(sql(PRODUCTS));
    query.push(" AND p.id IN (");
    let mut list = query.separated(",");
    for id in &ids {
        list.push_bind(*id);
    }
    query.push(")");
    let mut products = fetch_products(&state, query, &categories).await?;
    products.sort_by_key(|product| ids.iter().position(|id| *id == product.id));
    Ok(Json(products))
}

async fn categories(State(state): State<AppState>) -> Result<Json<Vec<Category>>, AppError> {
    let mut categories = read_categories(&state).await?;
    categories.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(Json(categories))
}

async fn product(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CatalogueProduct>, AppError> {
    // Any id that is not a product for sale, valid or not, gets the same 404.
    let id: i32 = id.parse().map_err(|_| AppError::NotFound("Product"))?;
    let categories = read_categories(&state).await?;
    let mut query = QueryBuilder::new(sql(PRODUCTS));
    query.push(" AND p.id=").push_bind(id);
    fetch_products(&state, query, &categories)
        .await?
        .pop()
        .map(Json)
        .ok_or(AppError::NotFound("Product"))
}

async fn fetch_products(
    state: &AppState,
    mut query: QueryBuilder<'_, MySql>,
    categories: &[Category],
) -> Result<Vec<CatalogueProduct>, AppError> {
    let rows: Vec<ProductRow> = query
        .build_query_as()
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;
    Ok(rows
        .into_iter()
        .map(|row| CatalogueProduct::new(row, categories))
        .collect())
}

async fn read_categories(state: &AppState) -> Result<Vec<Category>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(&sql(
        "SELECT setting_key,setting_value FROM {prefix}setting WHERE setting_key LIKE ?",
    ))
    .bind(format!("{}%", escape_like(CATEGORY_KEY_PREFIX)))
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(parse_categories(&rows))
}

/// Settings that do not follow the format are skipped, so a typo hides one
/// category instead of breaking the store.
fn parse_categories(rows: &[(String, String)]) -> Vec<Category> {
    let mut categories: Vec<Category> = Vec::new();
    for (key, value) in rows {
        let Some(id) = key
            .strip_prefix(CATEGORY_KEY_PREFIX)
            .and_then(|id| id.parse::<i32>().ok())
            .filter(|id| *id > 0)
        else {
            continue;
        };
        let Some((prefix, name)) = value.split_once(':') else {
            continue;
        };
        let (prefix, name) = (prefix.trim(), name.trim());
        if prefix.is_empty() || prefix.contains('-') || name.is_empty() {
            continue;
        }
        // Two categories with one prefix would make a product's category a guess.
        if categories
            .iter()
            .any(|category| category.prefix.eq_ignore_ascii_case(prefix))
        {
            continue;
        }
        categories.push(Category {
            id,
            name: name.to_owned(),
            prefix: prefix.to_owned(),
        });
    }
    categories
}

/// The category whose prefix is the part of the reference before the first
/// `-`, case ignored as in the database collation.
fn category_of<'a>(reference: &str, categories: &'a [Category]) -> Option<&'a Category> {
    let (prefix, _) = reference.split_once('-')?;
    categories
        .iter()
        .find(|category| category.prefix.eq_ignore_ascii_case(prefix))
}

/// Product ids in their order, without repeats; anything that is not a
/// positive number is skipped.
fn featured_ids(value: &str) -> Vec<i32> {
    let mut ids = Vec::new();
    for id in value
        .split(',')
        .filter_map(|id| id.trim().parse::<i32>().ok())
    {
        if id > 0 && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Makes `%`, `_` and `\` match themselves inside a `LIKE` pattern.
pub(crate) fn escape_like(text: &str) -> String {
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

    fn row(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    #[test]
    fn categories_skip_settings_out_of_format() {
        let categories = parse_categories(&[
            row("store.category.2", " MUG : Cerámica "),
            row("store.category.3", "BAG:Bolsos"),
            row("store.category.x", "OLD:Bad id"),
            row("store.category.0", "OLD:Zero id"),
            row("store.category.4", "No colon"),
            row("store.category.5", "A-B:Dash in prefix"),
            row("store.category.6", ":No prefix"),
            row("store.category.7", "TOY:"),
            row("store.category.8", "mug:Repeated prefix"),
        ]);
        let found: Vec<_> = categories
            .iter()
            .map(|category| {
                (
                    category.id,
                    category.prefix.as_str(),
                    category.name.as_str(),
                )
            })
            .collect();
        assert_eq!(found, [(2, "MUG", "Cerámica"), (3, "BAG", "Bolsos")]);
    }

    #[test]
    fn a_product_is_in_the_category_of_its_reference_prefix() {
        let categories = parse_categories(&[row("store.category.1", "MUG:Cerámica")]);
        assert_eq!(category_of("mug-7", &categories).map(|c| c.id), Some(1));
        assert_eq!(category_of("MUG-1-B", &categories).map(|c| c.id), Some(1));
        assert_eq!(category_of("MUGS-1", &categories), None);
        assert_eq!(category_of("MUG", &categories), None);
    }

    #[test]
    fn featured_ids_keep_their_order_once() {
        assert_eq!(featured_ids(" 3, 1,x,3,,-2,0,7 "), [3, 1, 7]);
        assert!(featured_ids("").is_empty());
    }
}
