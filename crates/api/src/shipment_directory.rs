//! Publishes business directory changes while the owners remain in the monolith.

use std::{collections::HashMap, time::Duration};

use domain::events::DomainEvent;
use sqlx::MySqlPool;

use crate::{error::AppError, events::EventBus, tables::sql};

type Snapshot = HashMap<(&'static str, i32), DomainEvent>;

pub(crate) async fn publish_changes(database: MySqlPool, events: EventBus) {
    let mut previous = Snapshot::new();
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        match publish_snapshot(&database, &events, &previous).await {
            Ok(next) => previous = next,
            Err(error) => eprintln!("Could not publish shipment directory changes: {error}"),
        }
    }
}

async fn publish_snapshot(
    database: &MySqlPool,
    events: &EventBus,
    previous: &Snapshot,
) -> Result<Snapshot, AppError> {
    let error = |_| AppError::Internal("Shipment directory snapshot failed".into());
    let mut tx = database.begin().await.map_err(error)?;
    let mut next = Snapshot::new();
    let customers: Vec<(i32, Option<i32>, String, bool)> =
        sqlx::query_as(&sql("SELECT id,user_id,name,active FROM {prefix}customer"))
            .fetch_all(&mut *tx)
            .await
            .map_err(error)?;
    for (customer_id, user_id, name, active) in customers {
        next.insert(
            ("customer", customer_id),
            DomainEvent::CustomerChanged {
                customer_id,
                user_id,
                name,
                active,
            },
        );
    }
    let users: Vec<(i32, String, String, bool)> = sqlx::query_as(&sql(
        "SELECT id,TRIM(CONCAT_WS(' ',name,last_name)),email,active FROM {prefix}app_user",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(error)?;
    for (user_id, name, email, active) in users {
        next.insert(
            ("user", user_id),
            DomainEvent::UserProfileChanged {
                user_id,
                name,
                email,
                active,
            },
        );
    }
    let collaborators: Vec<(i32, Option<i32>, bool, bool, bool)> = sqlx::query_as(&sql(
        "SELECT id,user_id,active,is_driver<>0,is_pickup_point<>0 FROM {prefix}v_collaborator",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(error)?;
    for (collaborator_id, user_id, active, driver, pickup_point) in collaborators {
        next.insert(
            ("collaborator", collaborator_id),
            DomainEvent::CollaboratorLogisticsChanged {
                collaborator_id,
                user_id,
                active,
                driver,
                pickup_point,
            },
        );
    }
    // The payment shown with each shipment, as the shipment detail picks it.
    let payments: Vec<(i32, String, String, Option<String>)> = sqlx::query_as(&sql(
        "SELECT p.shipment_id,CAST(p.status AS CHAR),CAST(p.method AS CHAR),CAST(p.paid_at AS CHAR)
         FROM {prefix}payment p WHERE p.shipment_id IS NOT NULL AND p.id=(
           SELECT l.id FROM {prefix}payment l WHERE l.shipment_id=p.shipment_id
           ORDER BY l.active_key IS NULL,l.id DESC LIMIT 1)",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(error)?;
    for (shipment_id, status, method, paid_at) in payments {
        next.insert(
            ("shipment_payment", shipment_id),
            DomainEvent::ShipmentPaymentChanged {
                shipment_id,
                status,
                method,
                paid_at,
            },
        );
    }
    for (key, event) in &next {
        if previous.get(key) != Some(event) {
            events.stage(&mut *tx, None, event.clone()).await?;
        }
    }
    // Keep historical display fields but revoke access when a row disappears.
    for (key, event) in previous {
        if next.contains_key(key) {
            continue;
        }
        let mut removed = event.clone();
        match &mut removed {
            DomainEvent::CustomerChanged { active, .. }
            | DomainEvent::UserProfileChanged { active, .. } => {
                *active = false;
            }
            DomainEvent::CollaboratorLogisticsChanged {
                active,
                driver,
                pickup_point,
                ..
            } => {
                *active = false;
                *driver = false;
                *pickup_point = false;
            }
            _ => continue,
        }
        events.stage(&mut *tx, None, removed).await?;
    }
    tx.commit().await.map_err(error)?;
    Ok(next)
}
