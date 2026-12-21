//! MariaDB outbox and workers for the API, behind the optional JetStream adapter.

use std::{env, time::Duration};

use chrono::NaiveDateTime;
use domain::{
    events::{DomainEvent, EventEnvelope},
    jetstream::{Broker, BrokerError, Environment},
};
use serde_json::{Value, json};
use sqlx::{MySqlExecutor, MySqlPool};

use crate::{
    alerts, audit, auth_projection, error::AppError, events::EventBus, registration, tables::sql,
};

#[cfg(test)]
mod tests;

const POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServiceMode {
    Monolith,
    ManagementBridge,
    Authentication,
}

pub struct JetStreamConfig {
    url: String,
    environment: Environment,
    registration: bool,
    shipment_directory: bool,
}

impl JetStreamConfig {
    pub fn from_env(table_prefix: &str) -> Result<Option<Self>, &'static str> {
        let url = match env::var("NATS_URL") {
            Ok(url) if !url.trim().is_empty() => url,
            Ok(_) | Err(env::VarError::NotPresent) => return Ok(None),
            Err(_) => return Err("Invalid NATS_URL"),
        };
        let environment = match env::var("NATS_ENV").as_deref() {
            Ok("dev") => Environment::Dev,
            Ok("prod") if table_prefix.is_empty() => Environment::Prod,
            Ok("prod") => {
                return Err("JetStream production requires the production database tables");
            }
            _ => return Err("NATS_ENV must be dev or prod when NATS_URL is set"),
        };
        let registration = match env::var("AUTH_JETSTREAM_REGISTRATION").as_deref() {
            Ok("true") => true,
            Ok("false" | "") | Err(env::VarError::NotPresent) => false,
            _ => return Err("AUTH_JETSTREAM_REGISTRATION must be true or false"),
        };
        let shipment_directory = match env::var("SHIPMENTS_DIRECTORY_BRIDGE").as_deref() {
            Ok("true") => true,
            Ok("false" | "") | Err(env::VarError::NotPresent) => false,
            _ => return Err("SHIPMENTS_DIRECTORY_BRIDGE must be true or false"),
        };
        Ok(Some(Self {
            url,
            environment,
            registration,
            shipment_directory,
        }))
    }

    /// Where management listens for shipments-api events, when the
    /// shipments directory bridge is on.
    pub fn shipments_bridge(&self) -> Option<(String, Environment)> {
        self.shipment_directory
            .then(|| (self.url.clone(), self.environment))
    }

    pub fn registration_enabled(&self) -> bool {
        self.registration
    }

    pub async fn start(self, database: MySqlPool, events: EventBus) -> Result<(), &'static str> {
        self.start_for(database, events, ServiceMode::Monolith)
            .await
    }

    pub async fn start_for(
        self,
        database: MySqlPool,
        events: EventBus,
        mode: ServiceMode,
    ) -> Result<(), &'static str> {
        if mode != ServiceMode::Monolith {
            if !self.registration {
                return Err("The authentication split requires JetStream registration");
            }
            sqlx::query(&sql(
                "SELECT event_id FROM {prefix}auth_customer_access LIMIT 0",
            ))
            .execute(&database)
            .await
            .map_err(|error| {
                eprintln!("Startup check failed: {error}");
                "The authentication split requires database script 0017 and its grants"
            })?;
        }
        sqlx::query(&sql(
            "SELECT source, published_at FROM {prefix}event LIMIT 0",
        ))
        .execute(&database)
        .await
        .map_err(|error| {
            eprintln!("Startup check failed: {error}");
            "The JetStream outbox requires database script 0004"
        })?;
        sqlx::query(&sql(
            "SELECT consumer, event_id FROM {prefix}event_receipt LIMIT 0",
        ))
        .execute(&database)
        .await
        .map_err(|error| {
            eprintln!("Startup check failed: {error}");
            "The JetStream consumer requires database script 0010 and its grants"
        })?;
        if self.registration {
            sqlx::query(&sql("SELECT user_id, request_digest, status, customer_id FROM {prefix}auth_registration LIMIT 0"))
            .execute(&database)
            .await
            .map_err(|error| {
                eprintln!("Startup check failed: {error}");
                "JetStream registration requires database script 0016 and its grants"
            })?;
        }
        // Durable consumers may already have acknowledged these events during a
        // previous process. Restore the cutoff before serving any requests.
        let recent: Vec<(String, String, String)> = sqlx::query_as(&sql(
            "SELECT type, CAST(data AS CHAR), CAST(occurred_at AS CHAR)
             FROM {prefix}event WHERE type IN ('user.disabled', 'permissions.changed')
             AND occurred_at >= TIMESTAMPADD(SECOND, -?, UTC_TIMESTAMP(3))",
        ))
        .bind(domain::jwt::ACCESS_SECONDS as i64)
        .fetch_all(&database)
        .await
        .map_err(|error| {
            eprintln!("Startup check failed: {error}");
            "Could not restore access token revocations"
        })?;
        for (kind, data, at) in recent {
            let data: Value = serde_json::from_str(&data).map_err(|_| "Invalid revocation data")?;
            let event: DomainEvent = serde_json::from_value(json!({"type": kind, "data": data}))
                .map_err(|_| "Invalid revocation event")?;
            let at = NaiveDateTime::parse_from_str(&at, "%Y-%m-%d %H:%M:%S%.f")
                .map_err(|_| "Invalid revocation timestamp")?;
            events
                .revocations()
                .apply(&EventEnvelope::new(event, None, at.and_utc()));
        }
        tokio::spawn(async move {
            let broker = loop {
                match Broker::connect(&self.url, self.environment).await {
                    Ok(broker) => break broker,
                    Err(_) => eprintln!("JetStream is unavailable; events remain in the database"),
                }
                tokio::time::sleep(POLL).await;
            };

            if self.shipment_directory && mode != ServiceMode::Authentication {
                tokio::spawn(crate::shipment_directory::publish_changes(
                    database.clone(),
                    events.clone(),
                ));
            }

            for kind in [
                "shipment.cancelled",
                "vehicle.deviated",
                "logistics_application.submitted",
            ]
            .into_iter()
            .filter(|_| mode != ServiceMode::Authentication)
            {
                let broker = broker.clone();
                let database = database.clone();
                tokio::spawn(async move {
                    loop {
                        let outcome = broker
                            .consume("api-alerts", kind, |event| {
                                let database = database.clone();
                                async move {
                                    alerts::handle_durable(&database, event)
                                        .await
                                        .map_err(Into::into)
                                }
                            })
                            .await;
                        if outcome.is_err() {
                            eprintln!("The JetStream alert consumer will reconnect");
                        }
                        tokio::time::sleep(POLL).await;
                    }
                });
            }

            for kind in ["user.disabled", "permissions.changed"] {
                let broker = broker.clone();
                let revocations = events.revocations().clone();
                tokio::spawn(async move {
                    loop {
                        let outcome = broker
                            .consume(
                                if mode == ServiceMode::Authentication {
                                    "auth-access"
                                } else {
                                    "api-access"
                                },
                                kind,
                                |event| {
                                    let revocations = revocations.clone();
                                    async move {
                                        revocations.apply(&event.envelope);
                                        Ok(())
                                    }
                                },
                            )
                            .await;
                        if outcome.is_err() {
                            eprintln!("The JetStream access consumer will reconnect");
                        }
                        tokio::time::sleep(POLL).await;
                    }
                });
            }

            for kind in [
                "customer.provision_requested",
                "customer.provision_finished",
            ]
            .into_iter()
            .filter(|kind| {
                self.registration
                    && match mode {
                        ServiceMode::Monolith => true,
                        ServiceMode::ManagementBridge => *kind == "customer.provision_requested",
                        ServiceMode::Authentication => *kind == "customer.provision_finished",
                    }
            }) {
                let broker = broker.clone();
                let database = database.clone();
                let events = events.clone();
                tokio::spawn(async move {
                    loop {
                        let outcome = broker
                            .consume("api-registration", kind, |event| {
                                let database = database.clone();
                                let events = events.clone();
                                async move {
                                    registration::durable::handle(&database, &events, event)
                                        .await
                                        .map_err(Into::into)
                                }
                            })
                            .await;
                        if outcome.is_err() {
                            eprintln!("The JetStream registration consumer will reconnect");
                        }
                        tokio::time::sleep(POLL).await;
                    }
                });
            }

            if mode == ServiceMode::ManagementBridge {
                tokio::spawn(auth_projection::publish_changes(
                    database.clone(),
                    events.clone(),
                ));
            }
            if mode == ServiceMode::ManagementBridge
                || (self.shipment_directory && mode != ServiceMode::Authentication)
            {
                let broker = broker.clone();
                let database = database.clone();
                tokio::spawn(async move {
                    loop {
                        let outcome = broker
                            .consume("management-auth-audit", "user.audit_recorded", |event| {
                                let database = database.clone();
                                async move {
                                    audit::handle_auth_event(&database, event)
                                        .await
                                        .map_err(Into::into)
                                }
                            })
                            .await;
                        if outcome.is_err() {
                            eprintln!("The JetStream audit worker will reconnect");
                        }
                        tokio::time::sleep(POLL).await;
                    }
                });
            }
            if mode == ServiceMode::Authentication {
                let broker = broker.clone();
                let database = database.clone();
                tokio::spawn(async move {
                    loop {
                        let outcome = broker
                            .consume("auth-projection", "auth.customer_access_changed", |event| {
                                let database = database.clone();
                                async move {
                                    auth_projection::consume(&database, event)
                                        .await
                                        .map_err(Into::into)
                                }
                            })
                            .await;
                        if outcome.is_err() {
                            eprintln!("The JetStream authentication projection will reconnect");
                        }
                        tokio::time::sleep(POLL).await;
                    }
                });
            }

            let mut tick = tokio::time::interval(POLL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                if relay_for(&database, &broker, mode == ServiceMode::Authentication)
                    .await
                    .is_err()
                {
                    eprintln!("Could not relay all pending events to JetStream");
                }
            }
        });
        Ok(())
    }
}

/// The executor is the business transaction when the event describes a write.
pub(crate) async fn insert(
    executor: impl MySqlExecutor<'_>,
    event: &EventEnvelope,
    source: &str,
) -> Result<(), AppError> {
    let wire = serde_json::to_value(&event.event)
        .map_err(|_| AppError::Internal("Could not encode domain event".into()))?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}event (type, data, actor, occurred_at, source)
         VALUES (?, ?, ?, ?, ?)",
    ))
    .bind(wire["type"].as_str())
    .bind(wire["data"].to_string())
    .bind(event.actor.as_deref())
    .bind(
        event
            .occurred_at
            .format("%Y-%m-%d %H:%M:%S%.3f")
            .to_string(),
    )
    .bind(source)
    .execute(executor)
    .await
    .map_err(|_| AppError::Internal("Could not store domain event".into()))?;
    Ok(())
}

pub async fn relay_once(database: &MySqlPool, broker: &Broker) -> Result<(), BrokerError> {
    relay_for(database, broker, false).await
}

async fn relay_for(
    database: &MySqlPool,
    broker: &Broker,
    auth_only: bool,
) -> Result<(), BrokerError> {
    type Row = (i64, String, String, Option<String>, String);
    // The monolith relays public checkout and fulfilment during the service rollout.
    let rows: Vec<Row> = sqlx::query_as(&sql(
        "SELECT id, type, CAST(data AS CHAR), actor, CAST(occurred_at AS CHAR)
         FROM {prefix}event
         WHERE IF(?, source='auth-service', source IN ('api', 'public-api', 'shipments-api')) AND published_at IS NULL
         ORDER BY id LIMIT 100",
    ))
    .bind(auth_only)
    .fetch_all(database)
    .await?;

    for (id, kind, stored, actor, occurred_at) in rows {
        let id_u64 = u64::try_from(id)?;
        let data: Value = serde_json::from_str(&stored)?;
        let recorded_at =
            NaiveDateTime::parse_from_str(&occurred_at, "%Y-%m-%d %H:%M:%S%.f")?.and_utc();
        let payload = serde_json::to_vec(&json!({
            "id": id_u64,
            "type": kind,
            "data": data,
            "actor": actor,
            "occurred_at": domain::time::to_madrid_string(&recorded_at)
        }))?;
        broker.publish(id_u64, &kind, payload).await?;
        // A crash between these two operations may redeliver the same id.
        sqlx::query(&sql(
            "UPDATE {prefix}event SET published_at = UTC_TIMESTAMP(3)
             WHERE id = ? AND published_at IS NULL AND IF(?, source='auth-service', source IN ('api', 'public-api', 'shipments-api'))",
        ))
        .bind(id)
        .bind(auth_only)
        .execute(database)
        .await?;
    }
    Ok(())
}
