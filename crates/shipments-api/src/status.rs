//! Manual status changes and cancellations (ENV-02).

use axum::{
    Json,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::HeaderMap,
};
use domain::{events::DomainEvent, shipment::ShipmentStatus, tables::sql};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::MySqlConnection;

use super::{
    access::{AccessError, AccessState},
    create::actor_email,
    detail, service_events,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StatusUpdate {
    pub(super) status: ShipmentStatus,
    latitude: Option<f64>,
    longitude: Option<f64>,
    comment: Option<String>,
}

impl StatusUpdate {
    /// A change without place or comment.
    pub(super) fn to(status: ShipmentStatus) -> Self {
        Self {
            status,
            latitude: None,
            longitude: None,
            comment: None,
        }
    }

    fn comment(&self) -> Option<&str> {
        self.comment
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    fn validate(&self) -> Result<(), AccessError> {
        let valid_coordinates = match (self.latitude, self.longitude) {
            (None, None) => true,
            (Some(lat), Some(lon)) => {
                (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
            }
            _ => false,
        };
        if !valid_coordinates
            || self
                .comment()
                .is_some_and(|text| text.chars().count() > 255)
            || self
                .comment
                .as_deref()
                .is_some_and(|text| text.chars().any(char::is_control))
        {
            return Err(AccessError::InvalidRequest(
                "Invalid shipment history details",
            ));
        }
        Ok(())
    }
}

pub(super) async fn update(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<StatusUpdate>, JsonRejection>,
) -> Result<Json<Value>, AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    let Json(update) =
        body.map_err(|_| AccessError::InvalidRequest("Invalid shipment status request"))?;
    change(&state, actor, id, update).await.map(Json)
}

pub(super) async fn cancel(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
) -> Result<Json<Value>, AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid shipment ID"))?;
    change(
        &state,
        actor,
        id,
        StatusUpdate::to(ShipmentStatus::Cancelled),
    )
    .await
    .map(Json)
}

async fn change(
    state: &AccessState,
    actor: i32,
    id: i32,
    update: StatusUpdate,
) -> Result<Value, AccessError> {
    update.validate()?;
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    let email = actor_email(&mut tx, actor).await?;
    move_to(&mut tx, actor, &email, id, &update).await?;
    let result = detail::details(&mut tx, id).await?;
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok(result)
}

/// Moves a shipment and stages its events and audit in the caller's transaction.
pub(super) async fn move_to(
    connection: &mut MySqlConnection,
    actor: i32,
    email: &str,
    id: i32,
    update: &StatusUpdate,
) -> Result<(), AccessError> {
    // The shipment row serializes all writers before they choose the next sequence.
    let _: i32 = sqlx::query_scalar(&sql(
        "SELECT id FROM {prefix}shipment WHERE id=? FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?
    .ok_or(AccessError::NotFound("Shipment"))?;
    let (sequence, raw): (i32, String) = sqlx::query_as(&sql(
        "SELECT sequence,CAST(status AS CHAR) FROM {prefix}shipment_status_history
         WHERE shipment_id=? ORDER BY sequence DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?
    .ok_or(AccessError::NotFound("Shipment history"))?;
    let previous: ShipmentStatus = raw.parse().map_err(|_| AccessError::Internal)?;
    if previous == update.status {
        return Ok(());
    }
    if !previous.allows(update.status) {
        return Err(AccessError::Conflict {
            code: "INVALID_SHIPMENT_TRANSITION",
            message: "Shipment cannot move to this status",
        });
    }
    let next_sequence = sequence.checked_add(1).ok_or(AccessError::Internal)?;
    sqlx::query(&sql(
        "UPDATE {prefix}shipment SET updated_at=UTC_TIMESTAMP() WHERE id=?",
    ))
    .bind(id)
    .execute(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    sqlx::query(&sql("INSERT INTO {prefix}shipment_status_history
         (shipment_id,sequence,status,user_id,latitude,longitude,comment,changed_at)
         VALUES (?,?,?,?,?,?,?,UTC_TIMESTAMP())"))
    .bind(id)
    .bind(next_sequence)
    .bind(update.status.value())
    .bind(actor)
    .bind(update.latitude)
    .bind(update.longitude)
    .bind(update.comment())
    .execute(&mut *connection)
    .await
    .map_err(|_| AccessError::Internal)?;
    let mut events = vec![
        (
            None,
            DomainEvent::UserAuditRecorded {
                user_id: actor,
                action: "update".into(),
                entity: "shipment".into(),
                entity_id: id,
                before: Some(json!({"status":previous.value()}).to_string()),
                after: Some(json!({"status":update.status.value()}).to_string()),
            },
        ),
        (
            Some(email),
            DomainEvent::ShipmentStatusChanged {
                shipment_id: id as u64,
                from: previous.value().into(),
                to: update.status.value().into(),
            },
        ),
    ];
    if update.status == ShipmentStatus::Cancelled {
        events.push((
            Some(email),
            DomainEvent::ShipmentCancelled {
                shipment_id: id as u64,
                during_delivery: previous == ShipmentStatus::OutForDelivery,
            },
        ));
    }
    for (actor, event) in events {
        service_events::stage(&mut *connection, actor, event)
            .await
            .map_err(|_| AccessError::Internal)?;
    }
    Ok(())
}
