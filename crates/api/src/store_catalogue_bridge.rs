//! Publishes management-owned products while the monolith still owns their writes.

use std::{collections::HashMap, time::Duration};

use domain::events::DomainEvent;
use serde_json::{Value, json};
use sqlx::MySqlPool;

use crate::{error::AppError, events::EventBus, tables::sql};

type Snapshot = HashMap<i32, DomainEvent>;
type ProductRow = (
    i32,
    Option<i32>,
    String,
    String,
    Option<String>,
    Option<i32>,
    String,
    Option<i32>,
    Option<i32>,
    bool,
);

/// Polling bridges the existing monolith writes. The final owner service
/// stages this event in its product mutation transaction instead.
pub async fn publish_changes(database: MySqlPool, events: EventBus) {
    let mut previous = loop {
        match last_published(&database).await {
            Ok(snapshot) => break snapshot,
            Err(error) => {
                eprintln!("Could not restore the catalogue snapshot: {error}");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    };
    let mut first = true;
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        match publish_snapshot(&database, &events, &previous, first).await {
            Ok(snapshot) => {
                previous = snapshot;
                first = false;
            }
            Err(error) => eprintln!("Could not publish catalogue changes: {error}"),
        }
    }
}

/// Restoring the previous events also detects a product that disappeared
/// while the process was stopped, rather than leaving its old copy on sale.
async fn last_published(database: &MySqlPool) -> Result<Snapshot, AppError> {
    let rows: Vec<String> =
        sqlx::query_scalar(&sql("SELECT CAST(e.data AS CHAR) FROM {prefix}event e
         JOIN (
            SELECT MAX(id) AS id FROM {prefix}event WHERE type='product.changed'
            GROUP BY JSON_VALUE(data,'$.product_id')
         ) latest ON latest.id=e.id"))
        .fetch_all(database)
        .await
        .map_err(database_error)?;
    let mut snapshot = Snapshot::new();
    for row in rows {
        let data: Value = serde_json::from_str(&row)
            .map_err(|error| AppError::Internal(format!("Invalid product event: {error}")))?;
        let event: DomainEvent =
            serde_json::from_value(json!({"type":"product.changed","data":data}))
                .map_err(|error| AppError::Internal(format!("Invalid product event: {error}")))?;
        if let DomainEvent::ProductChanged { product_id, .. } = &event {
            snapshot.insert(*product_id, event);
        }
    }
    Ok(snapshot)
}

async fn publish_snapshot(
    database: &MySqlPool,
    events: &EventBus,
    previous: &Snapshot,
    first: bool,
) -> Result<Snapshot, AppError> {
    let mut tx = database.begin().await.map_err(database_error)?;
    let rows: Vec<ProductRow> = sqlx::query_as(&sql(
        "SELECT id,collaborator_id,reference,name,description,price_cents,
         CAST(vat_rate AS CHAR),stock,weight_g,active FROM {prefix}product",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let mut next = Snapshot::new();
    for (
        product_id,
        collaborator_id,
        reference,
        name,
        description,
        price_cents,
        vat_rate,
        stock,
        weight_g,
        active,
    ) in rows
    {
        next.insert(
            product_id,
            DomainEvent::ProductChanged {
                product_id,
                collaborator_id,
                reference,
                name,
                description,
                price_cents,
                vat_rate,
                stock,
                weight_g,
                active,
            },
        );
    }
    // Keep an inactive tombstone for a deleted row. Every initial refresh
    // also republishes snapshots so that a newly created consumer can catch up.
    for (id, event) in previous {
        if !next.contains_key(id) {
            let mut tombstone = event.clone();
            if let DomainEvent::ProductChanged { active, .. } = &mut tombstone {
                *active = false;
            }
            next.insert(*id, tombstone);
        }
    }
    for (id, event) in &next {
        if first || previous.get(id) != Some(event) {
            events.stage(&mut *tx, None, event.clone()).await?;
        }
    }
    tx.commit().await.map_err(database_error)?;
    Ok(next)
}

fn database_error(error: sqlx::Error) -> AppError {
    AppError::Internal(format!("Catalogue snapshot failed: {error}"))
}
