//! Local read models supplied by the owners of the customer, user and payment records.

use std::time::Duration;

use domain::{
    events::{DomainEvent, StoredEvent},
    jetstream::Broker,
    tables::sql,
};
use sqlx::MySqlPool;

pub async fn start(database: MySqlPool, broker: Broker) -> Result<(), sqlx::Error> {
    sqlx::query(&sql(
        "SELECT customer_id FROM {prefix}shipment_customer LIMIT 0",
    ))
    .execute(&database)
    .await?;
    sqlx::query(&sql("SELECT user_id FROM {prefix}shipment_user LIMIT 0"))
        .execute(&database)
        .await?;
    sqlx::query(&sql(
        "SELECT collaborator_id FROM {prefix}shipment_collaborator LIMIT 0",
    ))
    .execute(&database)
    .await?;
    sqlx::query(&sql(
        "SELECT shipment_id FROM {prefix}shipment_payment LIMIT 0",
    ))
    .execute(&database)
    .await?;
    for kind in [
        "customer.changed",
        "user.profile_changed",
        "collaborator.logistics_changed",
        "shipment.payment_changed",
    ] {
        let database = database.clone();
        let broker = broker.clone();
        tokio::spawn(async move {
            loop {
                let _ = broker
                    .consume("shipments-directory", kind, |event| {
                        let database = database.clone();
                        async move { apply(&database, event).await.map_err(Into::into) }
                    })
                    .await;
                eprintln!("The shipment directory consumer will reconnect");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
    Ok(())
}

pub async fn apply(database: &MySqlPool, event: StoredEvent) -> Result<(), sqlx::Error> {
    match event.envelope.event {
        DomainEvent::CustomerChanged {
            customer_id,
            user_id,
            name,
            active,
        } => {
            sqlx::query(&sql("INSERT INTO {prefix}shipment_customer
             (customer_id,user_id,name,active,event_id) VALUES (?,?,?,?,?)
             ON DUPLICATE KEY UPDATE user_id=IF(VALUES(event_id)>event_id,VALUES(user_id),user_id),
             name=IF(VALUES(event_id)>event_id,VALUES(name),name),
             active=IF(VALUES(event_id)>event_id,VALUES(active),active),event_id=GREATEST(event_id,VALUES(event_id))"))
                .bind(customer_id).bind(user_id).bind(name).bind(active).bind(event.id)
                .execute(database).await?;
        }
        DomainEvent::UserProfileChanged {
            user_id,
            name,
            email,
            active,
        } => {
            sqlx::query(&sql("INSERT INTO {prefix}shipment_user
             (user_id,name,email,active,event_id) VALUES (?,?,?,?,?)
             ON DUPLICATE KEY UPDATE name=IF(VALUES(event_id)>event_id,VALUES(name),name),
             email=IF(VALUES(event_id)>event_id,VALUES(email),email),
             active=IF(VALUES(event_id)>event_id,VALUES(active),active),event_id=GREATEST(event_id,VALUES(event_id))"))
                .bind(user_id).bind(name).bind(email).bind(active).bind(event.id)
                .execute(database).await?;
        }
        DomainEvent::CollaboratorLogisticsChanged {
            collaborator_id,
            user_id,
            active,
            driver,
            pickup_point,
        } => {
            sqlx::query(&sql("INSERT INTO {prefix}shipment_collaborator
             (collaborator_id,user_id,active,driver,pickup_point,event_id) VALUES (?,?,?,?,?,?)
             ON DUPLICATE KEY UPDATE user_id=IF(VALUES(event_id)>event_id,VALUES(user_id),user_id),
             active=IF(VALUES(event_id)>event_id,VALUES(active),active),
             driver=IF(VALUES(event_id)>event_id,VALUES(driver),driver),
             pickup_point=IF(VALUES(event_id)>event_id,VALUES(pickup_point),pickup_point),
             event_id=GREATEST(event_id,VALUES(event_id))"))
            .bind(collaborator_id)
            .bind(user_id)
            .bind(active)
            .bind(driver)
            .bind(pickup_point)
            .bind(event.id)
            .execute(database)
            .await?;
        }
        DomainEvent::ShipmentPaymentChanged {
            shipment_id,
            status,
            method,
            paid_at,
        } => {
            sqlx::query(&sql("INSERT INTO {prefix}shipment_payment
             (shipment_id,status,method,paid_at,event_id) VALUES (?,?,?,?,?)
             ON DUPLICATE KEY UPDATE status=IF(VALUES(event_id)>event_id,VALUES(status),status),
             method=IF(VALUES(event_id)>event_id,VALUES(method),method),
             paid_at=IF(VALUES(event_id)>event_id,VALUES(paid_at),paid_at),
             event_id=GREATEST(event_id,VALUES(event_id))"))
            .bind(shipment_id)
            .bind(status)
            .bind(method)
            .bind(paid_at)
            .bind(event.id)
            .execute(database)
            .await?;
        }
        _ => {}
    }
    Ok(())
}
