//! Durable catalogue projection from management-owned product updates.

use std::time::Duration;

use domain::{
    events::{DomainEvent, StoredEvent},
    jetstream::{Broker, BrokerError},
    tables::sql,
};
use sqlx::MySqlPool;

/// Older deployments remain on the monolith until the catalogue migration
/// exists. The independent catalogue never falls back to the product table.
pub async fn check_schema(database: &MySqlPool) -> Result<(), sqlx::Error> {
    sqlx::query(&sql("SELECT event_id FROM {prefix}store_product LIMIT 0"))
        .execute(database)
        .await?;
    Ok(())
}

pub async fn apply(database: &MySqlPool, stored: StoredEvent) -> Result<(), BrokerError> {
    let DomainEvent::ProductChanged {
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
    } = stored.envelope.event
    else {
        return Ok(());
    };

    // Assign the event ID last: MariaDB evaluates duplicate-key assignments
    // in order, and all fields must compare to the prior event ID.
    sqlx::query(&sql(
        "INSERT INTO {prefix}store_product
            (product_id, collaborator_id, reference, name, description, price_cents, vat_rate, stock, weight_g, active, event_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON DUPLICATE KEY UPDATE
            collaborator_id=IF(VALUES(event_id)>event_id,VALUES(collaborator_id),collaborator_id),
            reference=IF(VALUES(event_id)>event_id,VALUES(reference),reference),
            name=IF(VALUES(event_id)>event_id,VALUES(name),name),
            description=IF(VALUES(event_id)>event_id,VALUES(description),description),
            price_cents=IF(VALUES(event_id)>event_id,VALUES(price_cents),price_cents),
            vat_rate=IF(VALUES(event_id)>event_id,VALUES(vat_rate),vat_rate),
            stock=IF(VALUES(event_id)>event_id,VALUES(stock),stock),
            weight_g=IF(VALUES(event_id)>event_id,VALUES(weight_g),weight_g),
            active=IF(VALUES(event_id)>event_id,VALUES(active),active),
            event_id=GREATEST(event_id,VALUES(event_id))",
    ))
    .bind(product_id)
    .bind(collaborator_id)
    .bind(reference)
    .bind(name)
    .bind(description)
    .bind(price_cents)
    .bind(vat_rate)
    .bind(stock)
    .bind(weight_g)
    .bind(active)
    .bind(stored.id)
    .execute(database)
    .await?;
    Ok(())
}

pub async fn start(database: MySqlPool, broker: Broker) -> Result<(), sqlx::Error> {
    check_schema(&database).await?;
    tokio::spawn(async move {
        loop {
            let _ = broker
                .consume("public-catalogue", "product.changed", |event| {
                    let database = database.clone();
                    async move { apply(&database, event).await }
                })
                .await;
            eprintln!("The public catalogue consumer will reconnect");
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
    Ok(())
}
