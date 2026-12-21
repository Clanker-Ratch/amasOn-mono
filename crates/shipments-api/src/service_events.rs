//! Store outgoing shipment events in the same transaction as their changes.

use domain::{events::DomainEvent, jetstream::BrokerError, tables::sql};
use sqlx::MySqlConnection;

pub(super) async fn stage(
    connection: &mut MySqlConnection,
    actor: Option<&str>,
    event: DomainEvent,
) -> Result<(), BrokerError> {
    let wire = serde_json::to_value(event)?;
    sqlx::query(&sql(
        "INSERT INTO {prefix}event (type,data,actor,source,occurred_at)
         VALUES (?,?,?,'shipments-api',UTC_TIMESTAMP(3))",
    ))
    .bind(wire["type"].as_str())
    .bind(wire["data"].to_string())
    .bind(actor)
    .execute(connection)
    .await?;
    Ok(())
}
