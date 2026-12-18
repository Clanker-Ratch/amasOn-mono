//! Session access projected from business data while its owners still run in the API.

use std::{collections::HashMap, time::Duration};

use domain::events::{DomainEvent, StoredEvent};
use sqlx::MySqlPool;

use crate::{error::AppError, events::EventBus, tables::sql};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CustomerAccess {
    pub customer_active: bool,
    driver: bool,
    pickup_point: bool,
    seller: bool,
}

impl CustomerAccess {
    pub(crate) fn services(self) -> Vec<&'static str> {
        [
            ("driver", self.driver),
            ("pickup_point", self.pickup_point),
            ("seller", self.seller),
        ]
        .into_iter()
        .filter_map(|(name, allowed)| allowed.then_some(name))
        .collect()
    }
}

pub(crate) async fn get(database: &MySqlPool, user_id: i32) -> Result<CustomerAccess, sqlx::Error> {
    let (customer_active, driver, pickup_point, seller) = sqlx::query_as(&sql(
        "SELECT customer_active, driver, pickup_point, seller FROM {prefix}auth_customer_access WHERE user_id=?",
    ))
    .bind(user_id)
    .fetch_optional(database)
    .await?
    .unwrap_or_default();
    Ok(CustomerAccess {
        customer_active,
        driver,
        pickup_point,
        seller,
    })
}

pub(crate) async fn check_ready(database: &MySqlPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&sql(
        "SELECT NOT EXISTS(SELECT 1 FROM {prefix}app_user u
         LEFT JOIN {prefix}auth_customer_access p ON p.user_id=u.id
         WHERE u.active=1 AND u.type IN ('employee','admin','collaborator','customer') AND p.user_id IS NULL)",
    ))
    .fetch_one(database)
    .await
}

pub(crate) async fn consume(database: &MySqlPool, stored: StoredEvent) -> Result<(), sqlx::Error> {
    let DomainEvent::CustomerAccessChanged {
        user_id,
        customer_active,
        driver,
        pickup_point,
        seller,
    } = stored.envelope.event
    else {
        return Ok(());
    };
    sqlx::query(&sql("INSERT INTO {prefix}auth_customer_access
         (user_id,customer_active,driver,pickup_point,seller,event_id) VALUES (?,?,?,?,?,?)
         ON DUPLICATE KEY UPDATE
         customer_active=IF(VALUES(event_id)>event_id,VALUES(customer_active),customer_active),
         driver=IF(VALUES(event_id)>event_id,VALUES(driver),driver),
         pickup_point=IF(VALUES(event_id)>event_id,VALUES(pickup_point),pickup_point),
         seller=IF(VALUES(event_id)>event_id,VALUES(seller),seller),
         event_id=GREATEST(event_id,VALUES(event_id))"))
    .bind(user_id)
    .bind(customer_active)
    .bind(driver)
    .bind(pickup_point)
    .bind(seller)
    .bind(stored.id)
    .execute(database)
    .await?;
    Ok(())
}

/// The monolithic API still owns the business data. Once the public and
/// shipments services are extracted, they publish the corresponding updates.
pub(crate) async fn publish_changes(database: MySqlPool, events: EventBus) {
    let mut previous = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        match snapshot(&database, &events, &previous).await {
            Ok(next) => previous = next,
            Err(error) => eprintln!("Could not publish customer access changes: {error}"),
        }
    }
}

async fn snapshot(
    database: &MySqlPool,
    events: &EventBus,
    previous: &HashMap<i32, CustomerAccess>,
) -> Result<HashMap<i32, CustomerAccess>, AppError> {
    let failed = |_| AppError::Internal("Authentication projection update failed".into());
    let mut tx = database.begin().await.map_err(failed)?;
    let rows = sqlx::query_as::<_, (i32, bool, bool, bool, bool)>(&sql(
        "SELECT u.id,
            EXISTS(SELECT 1 FROM {prefix}customer c WHERE c.user_id=u.id AND c.active=1),
            EXISTS(SELECT 1 FROM {prefix}v_collaborator c WHERE c.user_id=u.id AND c.active=1 AND c.is_driver<>0),
            (EXISTS(SELECT 1 FROM {prefix}v_collaborator c WHERE c.user_id=u.id AND c.active=1 AND c.is_pickup_point<>0)
                OR EXISTS(SELECT 1 FROM {prefix}pickup_point p WHERE p.user_id=u.id AND p.active=1)),
            EXISTS(SELECT 1 FROM {prefix}v_collaborator c WHERE c.user_id=u.id AND c.active=1 AND c.is_seller<>0)
         FROM {prefix}app_user u WHERE u.active=1 AND u.type IN ('employee','admin','collaborator','customer')",
    ))
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let mut next = HashMap::new();
    for (user_id, customer_active, driver, pickup_point, seller) in rows {
        let entry = CustomerAccess {
            customer_active,
            driver,
            pickup_point,
            seller,
        };
        if previous.get(&user_id) != Some(&entry) {
            events
                .stage(
                    &mut *tx,
                    None,
                    DomainEvent::CustomerAccessChanged {
                        user_id,
                        customer_active,
                        driver,
                        pickup_point,
                        seller,
                    },
                )
                .await?;
        }
        next.insert(user_id, entry);
    }
    tx.commit().await.map_err(failed)?;
    Ok(next)
}
