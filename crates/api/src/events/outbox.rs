//! MariaDB outbox and workers for the API, behind the optional JetStream adapter.

use std::{env, time::Duration};

use chrono::NaiveDateTime;
use domain::{
    events::EventEnvelope,
    jetstream::{Broker, BrokerError, Environment},
};
use serde_json::{Value, json};
use sqlx::{MySqlExecutor, MySqlPool};

use crate::{alerts, error::AppError, tables::sql};

#[cfg(test)]
mod tests;

const POLL: Duration = Duration::from_secs(2);

pub struct JetStreamConfig {
    url: String,
    environment: Environment,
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
        Ok(Some(Self { url, environment }))
    }

    pub async fn start(self, database: MySqlPool) -> Result<(), &'static str> {
        sqlx::query(&sql(
            "SELECT source, published_at FROM {prefix}event LIMIT 0",
        ))
        .execute(&database)
        .await
        .map_err(|_| "The JetStream outbox requires database script 0004")?;
        sqlx::query(&sql(
            "SELECT consumer, event_id FROM {prefix}event_receipt LIMIT 0",
        ))
        .execute(&database)
        .await
        .map_err(|_| "The JetStream consumer requires database script 0010 and its grants")?;
        tokio::spawn(async move {
            let broker = loop {
                match Broker::connect(&self.url, self.environment).await {
                    Ok(broker) => break broker,
                    Err(_) => eprintln!("JetStream is unavailable; events remain in the database"),
                }
                tokio::time::sleep(POLL).await;
            };

            for kind in [
                "shipment.cancelled",
                "vehicle.deviated",
                "logistics_application.submitted",
            ] {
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

            let mut tick = tokio::time::interval(POLL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                if relay_once(&database, &broker).await.is_err() {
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
    type Row = (i64, String, String, Option<String>, String);
    // The monolith owns both sources until public-api is extracted.
    let rows: Vec<Row> = sqlx::query_as(&sql(
        "SELECT id, type, CAST(data AS CHAR), actor, CAST(occurred_at AS CHAR)
         FROM {prefix}event
         WHERE source IN ('api', 'public-api') AND published_at IS NULL
         ORDER BY id LIMIT 100",
    ))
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
             WHERE id = ? AND published_at IS NULL AND source IN ('api', 'public-api')",
        ))
        .bind(id)
        .execute(database)
        .await?;
    }
    Ok(())
}
