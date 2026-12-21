//! Correlates store orders and authorised payments from JetStream.

use std::time::Duration;

use domain::{
    events::{DomainEvent, OrderFulfilment, StoredEvent},
    jetstream::{Broker, BrokerError},
    tables::sql,
};
use serde_json::json;
use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

const RETRY_DELAY: Duration = Duration::from_secs(2);

pub async fn start(database: MySqlPool, broker: Broker) -> Result<(), sqlx::Error> {
    sqlx::query(&sql(
        "SELECT order_id FROM {prefix}shipment_fulfilment LIMIT 0",
    ))
    .execute(&database)
    .await?;
    for kind in [
        "order.placed",
        "payment.confirmed",
        "order.reservation_released",
    ] {
        let database = database.clone();
        let broker = broker.clone();
        tokio::spawn(async move {
            loop {
                let _ = broker
                    .consume("shipments-fulfilment", kind, |event| {
                        let database = database.clone();
                        async move { apply(&database, event).await }
                    })
                    .await;
                eprintln!("The shipment fulfilment consumer will reconnect");
                tokio::time::sleep(RETRY_DELAY).await;
            }
        });
    }
    Ok(())
}

/// Acknowledge either half independently once persisted. A row lock serialises
/// concurrent deliveries for an order, including replays from a previous run.
pub async fn apply(database: &MySqlPool, stored: StoredEvent) -> Result<(), BrokerError> {
    let (order_id, snapshot, paid_cents, released) = match stored.envelope.event {
        DomainEvent::OrderPlaced {
            order_id,
            fulfilment,
        } => (
            order_id,
            Some(serde_json::to_string(&fulfilment)?),
            None,
            false,
        ),
        DomainEvent::PaymentConfirmed {
            order_id,
            amount_cents,
            shipment_pending: true,
            ..
        } => (order_id, None, Some(amount_cents), false),
        DomainEvent::OrderReservationReleased { order_id } => (order_id, None, None, true),
        _ => return Ok(()),
    };
    if order_id <= 0 || paid_cents.is_some_and(|amount| amount <= 0) {
        return Err("Invalid order fulfilment event".into());
    }
    let mut tx = database.begin().await?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_fulfilment (order_id) VALUES (?)
         ON DUPLICATE KEY UPDATE order_id = order_id",
    ))
    .bind(order_id)
    .execute(&mut *tx)
    .await?;
    let (old_snapshot, old_amount, shipment_id, cancelled): (
        Option<String>,
        Option<i32>,
        Option<i32>,
        bool,
    ) = sqlx::query_as(&sql(
        "SELECT CAST(order_snapshot AS CHAR), paid_cents, shipment_id, cancelled
             FROM {prefix}shipment_fulfilment WHERE order_id = ? FOR UPDATE",
    ))
    .bind(order_id)
    .fetch_one(&mut *tx)
    .await?;
    if shipment_id.is_some() || cancelled {
        tx.commit().await?;
        return Ok(());
    }
    if released {
        if old_amount.is_some() {
            return Err("Cannot release fulfilment after payment confirmation".into());
        }
        sqlx::query(&sql(
            "UPDATE {prefix}shipment_fulfilment SET cancelled=TRUE, order_snapshot=NULL WHERE order_id=?",
        ))
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    if old_snapshot
        .as_ref()
        .zip(snapshot.as_ref())
        .is_some_and(|(a, b)| a != b)
        || old_amount.zip(paid_cents).is_some_and(|(a, b)| a != b)
    {
        return Err("Conflicting fulfilment events for one order".into());
    }
    let snapshot = old_snapshot.or(snapshot);
    let paid_cents = old_amount.or(paid_cents);
    let shipment_id = match (snapshot.as_deref(), paid_cents) {
        (Some(snapshot), Some(paid_cents)) => {
            let order: OrderFulfilment = serde_json::from_str(snapshot)?;
            if order.total_cents != paid_cents {
                return Err("Authorised amount differs from the checkout total".into());
            }
            Some(register_paid(&mut tx, order_id, order).await?)
        }
        _ => None,
    };
    sqlx::query(&sql(
        "UPDATE {prefix}shipment_fulfilment
         SET order_snapshot = ?, paid_cents = ?, shipment_id = ? WHERE order_id = ?",
    ))
    .bind(snapshot.filter(|_| shipment_id.is_none()))
    .bind(paid_cents)
    .bind(shipment_id)
    .bind(order_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn register_paid(
    tx: &mut MySqlConnection,
    order_id: i32,
    order: OrderFulfilment,
) -> Result<i32, BrokerError> {
    let random = Uuid::new_v4().simple().to_string();
    let tracking_code = format!("AMS-{}", random[..16].to_ascii_uppercase());
    let row = sqlx::query(&sql(
        "INSERT INTO {prefix}shipment
         (tracking_code, qr_code, order_id, customer_id, rate_id, sender_name, sender_address,
          recipient_name, recipient_email, recipient_phone, recipient_address, recipient_postal_code,
          recipient_city, weight_g, amount_cents, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    ))
    .bind(&tracking_code)
    .bind(&tracking_code)
    .bind(order_id)
    .bind(order.customer_id)
    .bind(order.rate_id)
    .bind(order.sender_name)
    .bind(order.sender_address)
    .bind(order.recipient_name)
    .bind(order.recipient_email)
    .bind(order.recipient_phone)
    .bind(order.recipient_address)
    .bind(order.recipient_postal_code)
    .bind(order.recipient_city)
    .bind(order.weight_grams)
    .bind(order.shipping_cents)
    .execute(&mut *tx)
    .await?;
    let shipment_id = i32::try_from(row.last_insert_id())?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}shipment_status_history (shipment_id, sequence, status, changed_at)
         VALUES (?, 1, 'registered', UTC_TIMESTAMP()), (?, 2, 'paid', UTC_TIMESTAMP())",
    ))
    .bind(shipment_id)
    .bind(shipment_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}event (type, data, source, occurred_at)
         VALUES ('shipment.registered', ?, 'shipments-api', UTC_TIMESTAMP(3))",
    ))
    .bind(
        json!({ "shipment_id": shipment_id, "tracking_code": tracking_code, "order_id": order_id })
            .to_string(),
    )
    .execute(tx)
    .await?;
    Ok(shipment_id)
}
