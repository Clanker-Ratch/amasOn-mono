//! Alerts of each user's role (NOT-01): the rows of the `alert` table behind
//! the bell of the web. Other modules never write them: this one listens to
//! the domain events (ADR 0005) and turns some of them into alerts.

use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::PathRejection, rejection::QueryRejection},
    http::StatusCode,
    routing::{get, post},
};
use chrono::NaiveDateTime;
use domain::events::{DomainEvent, EventEnvelope, StoredEvent};
use serde::{Deserialize, Serialize};
use sqlx::{MySqlConnection, MySqlPool};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;

use crate::{
    AppState,
    auth::EmployeeAccess,
    error::AppError,
    events::EventBus,
    notifications::{NotificationKind, Notifications},
    tables::sql,
};

/// Newest alerts returned by one list: the bell shows the latest ones and
/// the unread count covers the rest.
const LIST_LIMIT: i64 = 50;

/// `alert.message` is a `VARCHAR(255)`.
const MESSAGE_MAX_CHARS: usize = 255;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/alerts", get(list))
        .route("/api/v1/alerts/{id}/read", post(mark_read))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    #[serde(default)]
    unread: bool,
}

#[derive(Serialize)]
struct AlertList {
    /// Every unread alert of the caller, not only the ones listed.
    unread: i64,
    alerts: Vec<Alert>,
}

#[derive(Serialize)]
struct Alert {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    entity: String,
    entity_id: i64,
    message: String,
    is_read: bool,
    created_at: String,
}

// An alert belongs to the caller when it names them, or when it names no
// user and goes to the caller's department.
const VISIBLE: &str = "(a.user_id = ? OR (a.user_id IS NULL AND a.department_id = (
        SELECT department_id FROM {prefix}app_user WHERE id = ?)))";

async fn list(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<AlertList>, AppError> {
    let Query(query) = query?;
    let unread: i64 = sqlx::query_scalar(&sql(&format!(
        "SELECT COUNT(*) FROM {{prefix}}alert AS a WHERE a.is_read = 0 AND {VISIBLE}"
    )))
    .bind(caller.user_id)
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;

    let only_unread = if query.unread {
        " AND a.is_read = 0"
    } else {
        ""
    };
    let rows: Vec<(i64, String, String, i64, String, bool, String)> =
        sqlx::query_as(&sql(&format!(
            "SELECT a.id, CAST(a.type AS CHAR), a.entity, a.entity_id, a.message,
                a.is_read <> 0, CAST(a.created_at AS CHAR)
             FROM {{prefix}}alert AS a
             WHERE {VISIBLE}{only_unread}
             ORDER BY a.created_at DESC, a.id DESC LIMIT ?"
        )))
        .bind(caller.user_id)
        .bind(caller.user_id)
        .bind(LIST_LIMIT)
        .fetch_all(&state.database)
        .await
        .map_err(database_error)?;

    let alerts = rows
        .into_iter()
        .map(
            |(id, kind, entity, entity_id, message, is_read, created_at)| {
                Ok(Alert {
                    id,
                    kind,
                    entity,
                    entity_id,
                    message,
                    is_read,
                    created_at: madrid(&created_at)?,
                })
            },
        )
        .collect::<Result<_, AppError>>()?;
    Ok(Json(AlertList { unread, alerts }))
}

/// Marks one of the caller's alerts as read. Reading it again is not an
/// error. Someone else's alert is 404, so its id reveals nothing.
async fn mark_read(
    State(state): State<AppState>,
    caller: EmployeeAccess,
    path: Result<Path<i64>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let Path(id) = path?;
    let found: bool = sqlx::query_scalar(&sql(&format!(
        "SELECT EXISTS(SELECT 1 FROM {{prefix}}alert AS a WHERE a.id = ? AND {VISIBLE})"
    )))
    .bind(id)
    .bind(caller.user_id)
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(database_error)?;
    if !found {
        return Err(AppError::NotFound("alert"));
    }
    sqlx::query(&sql("UPDATE {prefix}alert SET is_read = 1 WHERE id = ?"))
        .bind(id)
        .execute(&state.database)
        .await
        .map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The database keeps UTC and the API speaks Madrid time.
fn madrid(stored: &str) -> Result<String, AppError> {
    let instant = NaiveDateTime::parse_from_str(stored, "%Y-%m-%d %H:%M:%S%.f")
        .map_err(|_| AppError::Internal("Unreadable alert date".into()))?
        .and_utc();
    Ok(domain::time::to_madrid_string(&instant))
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Alert query failed".into())
}

/// An alert to create for every user whose roles grant `permission`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NewAlert {
    /// A value of the `alert.type` column.
    pub kind: &'static str,
    pub entity: &'static str,
    pub entity_id: u64,
    pub message: String,
    pub permission: &'static str,
}

/// The alert an event raises, if any.
pub(crate) fn alert_for(event: &DomainEvent) -> Option<NewAlert> {
    let alert = match event {
        DomainEvent::ShipmentCancelled {
            shipment_id,
            during_delivery: true,
        } => NewAlert {
            kind: "delivery_cancellation",
            entity: "shipment",
            entity_id: *shipment_id,
            message: format!("Shipment {shipment_id} was cancelled while out for delivery"),
            permission: "tracking.view",
        },
        DomainEvent::VehicleDeviated {
            vehicle,
            route_id,
            distance_m,
        } => NewAlert {
            kind: "route_deviation",
            entity: "route",
            entity_id: *route_id,
            message: format!("Vehicle {vehicle} is {distance_m} m off route {route_id}"),
            permission: "tracking.view",
        },
        DomainEvent::LogisticsApplicationSubmitted {
            application_id,
            service,
            ..
        } => NewAlert {
            kind: "logistics_application",
            entity: "logistics_application",
            entity_id: *application_id,
            message: format!("New {service} application {application_id} waiting for review"),
            permission: "logistics.collaborators.approve",
        },
        _ => return None,
    };
    Some(NewAlert {
        message: alert.message.chars().take(MESSAGE_MAX_CHARS).collect(),
        ..alert
    })
}

/// Writes one alert for each active employee whose roles grant the
/// permission, so each person reads theirs on their own (see `alert` in
/// `docs/data-model.md`). The grant rules are those of
/// `EmployeeAccess::allows`, without its administrator shortcut: the
/// administrator would otherwise get every alert of every area.
///
/// Returns each recipient with the id of their alert, so they can be told
/// once the caller commits. One row per insert is what gives those ids;
/// the recipients of an alert are a handful of people.
///
/// `created_at` is set with `UTC_TIMESTAMP()`, not left to the column
/// default, so it is UTC whatever the time zone of the database session.
async fn write(
    connection: &mut MySqlConnection,
    alert: &NewAlert,
) -> Result<Vec<(i32, u64)>, sqlx::Error> {
    let recipients: Vec<i32> = sqlx::query_scalar(&sql("SELECT DISTINCT employee.id
         FROM {prefix}app_user AS employee
         JOIN {prefix}user_role AS ur ON ur.user_id = employee.id
         JOIN {prefix}role AS r ON r.id = ur.role_id
         JOIN {prefix}role_permission AS rp ON rp.role_id = r.id
         JOIN {prefix}permission AS p ON p.id = rp.permission_id
         WHERE employee.active = 1 AND employee.type IN ('employee', 'admin')
             AND p.code = ?
             AND (r.department_id IS NULL OR r.department_id = employee.department_id)
             AND (p.department_id IS NULL OR p.department_id = employee.department_id)
         ORDER BY employee.id"))
    .bind(alert.permission)
    .fetch_all(&mut *connection)
    .await?;

    let mut written = Vec::with_capacity(recipients.len());
    for user_id in recipients {
        let result = sqlx::query(&sql(
            "INSERT INTO {prefix}alert (type, entity, entity_id, message, user_id, created_at)
             VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP())",
        ))
        .bind(alert.kind)
        .bind(alert.entity)
        .bind(alert.entity_id)
        .bind(&alert.message)
        .bind(user_id)
        .execute(&mut *connection)
        .await?;
        written.push((user_id, result.last_insert_id()));
    }
    Ok(written)
}

/// Tells each recipient about their new alert. Only after the commit.
fn announce(notifications: &Notifications, written: &[(i32, u64)]) {
    for &(user_id, alert_id) in written {
        notifications.notify(user_id, NotificationKind::AlertCreated, alert_id);
    }
}

pub(crate) async fn handle_durable(
    database: &MySqlPool,
    notifications: &Notifications,
    event: StoredEvent,
) -> Result<(), sqlx::Error> {
    let Some(alert) = alert_for(&event.envelope.event) else {
        return Ok(());
    };
    let mut transaction = database.begin().await?;
    // Both the receipt and side effects commit before the message is
    // acknowledged. A second delivery of the same id writes no new alerts.
    let receipt = sqlx::query(&sql(
        "INSERT IGNORE INTO {prefix}event_receipt (consumer, event_id) VALUES ('api-alerts', ?)",
    ))
    .bind(event.id)
    .execute(&mut *transaction)
    .await?;
    let written = if receipt.rows_affected() != 0 {
        write(&mut transaction, &alert).await?
    } else {
        Vec::new()
    };
    transaction.commit().await?;
    announce(notifications, &written);
    Ok(())
}

/// Creates the alerts of every event published on `bus` until the bus is
/// dropped, and tells their recipients through the bus's notifications. It
/// subscribes before returning, so no event published after the call is
/// missed. A failed write is reported and the writer carries on.
pub fn spawn_alert_writer(bus: &EventBus, database: MySqlPool) -> JoinHandle<()> {
    let mut events = bus.subscribe();
    let notifications = bus.notifications().clone();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(envelope) => handle(&database, &notifications, &envelope).await,
                Err(RecvError::Lagged(missed)) => {
                    eprintln!("the alert writer fell behind and missed {missed} events");
                }
                Err(RecvError::Closed) => break,
            }
        }
    })
}

async fn handle(
    database: &MySqlPool,
    notifications: &Notifications,
    envelope: &Arc<EventEnvelope>,
) {
    let Some(alert) = alert_for(&envelope.event) else {
        return;
    };
    // One transaction, so the recipients get all of their alerts or none.
    let written = async {
        let mut transaction = database.begin().await?;
        let written = write(&mut transaction, &alert).await?;
        transaction.commit().await?;
        Ok::<_, sqlx::Error>(written)
    }
    .await;
    match written {
        Ok(written) => announce(notifications, &written),
        Err(error) => eprintln!("could not create a {} alert: {error}", alert.kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancellation_out_for_delivery_alerts_the_live_map() {
        let alert = alert_for(&DomainEvent::ShipmentCancelled {
            shipment_id: 42,
            during_delivery: true,
        })
        .unwrap();
        assert_eq!(
            alert,
            NewAlert {
                kind: "delivery_cancellation",
                entity: "shipment",
                entity_id: 42,
                message: "Shipment 42 was cancelled while out for delivery".into(),
                permission: "tracking.view",
            }
        );
    }

    #[test]
    fn a_cancellation_in_the_warehouse_is_not_urgent() {
        assert_eq!(
            alert_for(&DomainEvent::ShipmentCancelled {
                shipment_id: 42,
                during_delivery: false,
            }),
            None
        );
    }

    #[test]
    fn a_deviation_alerts_the_live_map() {
        let alert = alert_for(&DomainEvent::VehicleDeviated {
            vehicle: "van-3".into(),
            route_id: 7,
            distance_m: 2500,
        })
        .unwrap();
        assert_eq!(alert.kind, "route_deviation");
        assert_eq!((alert.entity, alert.entity_id), ("route", 7));
        assert_eq!(alert.message, "Vehicle van-3 is 2500 m off route 7");
        assert_eq!(alert.permission, "tracking.view");
    }

    #[test]
    fn a_pending_application_alerts_whoever_approves_them() {
        let alert = alert_for(&DomainEvent::LogisticsApplicationSubmitted {
            application_id: 5,
            collaborator_id: 9,
            service: "pickup_point".into(),
        })
        .unwrap();
        assert_eq!(alert.kind, "logistics_application");
        assert_eq!(
            (alert.entity, alert.entity_id),
            ("logistics_application", 5)
        );
        assert_eq!(alert.permission, "logistics.collaborators.approve");
    }

    #[test]
    fn other_events_raise_no_alert() {
        assert_eq!(
            alert_for(&DomainEvent::DeliveryCompleted { shipment_id: 1 }),
            None
        );
        assert_eq!(alert_for(&DomainEvent::UserLoggedIn {}), None);
    }

    #[test]
    fn the_message_fits_the_column() {
        let alert = alert_for(&DomainEvent::VehicleDeviated {
            vehicle: "v".repeat(400),
            route_id: 1,
            distance_m: 1,
        })
        .unwrap();
        assert_eq!(alert.message.chars().count(), MESSAGE_MAX_CHARS);
    }

    #[test]
    fn dates_go_out_in_madrid_time() {
        assert_eq!(
            madrid("2026-12-17 11:30:00").unwrap(),
            "2026-12-17T12:30:00+01:00"
        );
    }
}
