//! Read-only shipping rates shared by the independent service and fallback.

use domain::{
    shipment::{Rate, RateRow},
    tables::sql,
};
use sqlx::MySqlExecutor;

pub async fn available(
    executor: impl MySqlExecutor<'_>,
    kind: Option<&str>,
) -> Result<Vec<Rate>, sqlx::Error> {
    let rows = sqlx::query_as::<_, RateRow>(&sql(
        "SELECT id, CAST(type AS CHAR), name, max_weight_g,
         COALESCE(max_length_cm,32767), COALESCE(max_width_cm,32767), COALESCE(max_height_cm,32767), price_cents
         FROM {prefix}rate WHERE active=1 AND (? IS NULL OR type=?) ORDER BY price_cents,id",
    ))
    .bind(kind)
    .bind(kind)
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(Rate::from).collect())
}
