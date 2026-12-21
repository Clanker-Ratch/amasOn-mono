//! Authenticated route mutations. Auditing is delivered to Management as an event.

use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::HeaderMap,
};
use domain::{events::DomainEvent, tables::sql};
use sqlx::MySqlConnection;

use super::{
    access::{AccessError, AccessState},
    route_plan::{self, RouteAudit, RouteEdit, WriteError},
    route_read::{self, DayQuery, RouteView},
    service_events,
};

pub(super) async fn propose(
    State(state): State<AccessState>,
    headers: HeaderMap,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let date = route_read::day(query)?;
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    let audit = route_plan::propose(&mut tx, date)
        .await
        .map_err(AccessError::RouteWrite)?;
    stage_audit(&mut tx, actor, audit).await?;
    let routes = route_read::read_day(&mut tx, date)
        .await
        .map_err(route_read::read_error)?;
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok(Json(routes))
}

pub(super) async fn edit(
    State(state): State<AccessState>,
    headers: HeaderMap,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<RouteEdit>, JsonRejection>,
) -> Result<Json<RouteView>, AccessError> {
    let actor = state.require_employee(&headers, "shipments.manage")?;
    let Path(id) = path.map_err(|_| AccessError::InvalidRequest("Invalid route ID"))?;
    let Json(edit) = body.map_err(|_| AccessError::InvalidRequest("Invalid route edit"))?;
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(|_| AccessError::Internal)?;
    let (confirm, audit) = route_plan::edit(&mut tx, actor, id, edit)
        .await
        .map_err(AccessError::RouteWrite)?;
    stage_audit(&mut tx, actor, audit).await?;
    let view = route_read::read_one(&mut tx, id)
        .await
        .map_err(route_read::read_error)?
        .ok_or(AccessError::RouteWrite(WriteError::NotFound("Route")))?;
    if confirm {
        let email: String = sqlx::query_scalar(&sql(
            "SELECT email FROM {prefix}shipment_user WHERE user_id=? AND active=1",
        ))
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| AccessError::Internal)?
        .ok_or(AccessError::DirectoryUnavailable)?;
        let (vehicle, driver) = view.parties();
        service_events::stage(
            &mut tx,
            Some(&email),
            DomainEvent::RouteConfirmed {
                route_id: id as u64,
                vehicle,
                driver,
            },
        )
        .await
        .map_err(|_| AccessError::Internal)?;
    }
    tx.commit().await.map_err(|_| AccessError::Internal)?;
    Ok(Json(view))
}

async fn stage_audit(
    connection: &mut MySqlConnection,
    actor: i32,
    records: Vec<RouteAudit>,
) -> Result<(), AccessError> {
    for record in records {
        service_events::stage(
            connection,
            None,
            DomainEvent::UserAuditRecorded {
                user_id: actor,
                action: record.action.to_owned(),
                entity: record.entity.to_owned(),
                entity_id: record.id,
                before: record.before.map(|value| value.to_string()),
                after: record.after.map(|value| value.to_string()),
            },
        )
        .await
        .map_err(|_| AccessError::Internal)?;
    }
    Ok(())
}
