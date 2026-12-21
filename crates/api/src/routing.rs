//! Route proposal and confirmation (RUT-02). The system proposes one route per
//! vehicle with the parcels assigned to it, and the logistics manager confirms
//! or reorders it. Nothing goes out for delivery before that: the driver can
//! only start a `confirmed` route (see `shipments::driver_route`).

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    routing::{get, patch, post},
};
use chrono::{NaiveDate, Utc};
use domain::{events::DomainEvent, geo::Point};
use serde::Deserialize;
use shipments_api::route_plan::{self, RouteEdit, WriteError};
use shipments_api::route_read::{RouteReadError, RouteRow, RouteView, assemble};
use sqlx::MySqlConnection;

use crate::{
    AppState, audit,
    auth::{RequirePermission, RoutePermission},
    error::AppError,
    tables::sql,
};

/// The routes of the day are managed by logistics, like shipments. A separate
/// code for the manager needs a role of the database team first.
struct ManageRoutes;

impl RoutePermission for ManageRoutes {
    const CODE: &'static str = "shipments.manage";
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/routes", get(list))
        .route("/api/v1/routes/propose", post(propose))
        .route("/api/v1/routes/{id}", patch(edit))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DayQuery {
    /// `YYYY-MM-DD`; today (Europe/Madrid) when missing.
    date: Option<String>,
}

fn database_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Route database operation failed".into())
}

fn route_write_error(error: WriteError) -> AppError {
    match error {
        WriteError::Database => AppError::Internal("Route database operation failed".into()),
        WriteError::InvalidRequest(message) => AppError::InvalidRequest(message),
        WriteError::Internal(message) => AppError::Internal(message),
        WriteError::NotFound(entity) => AppError::NotFound(entity),
        WriteError::Conflict { code, message } => AppError::Conflict { code, message },
    }
}

fn route_read_error(error: RouteReadError) -> AppError {
    match error {
        RouteReadError::Timestamp => AppError::Internal("Invalid shipment timestamp".into()),
        RouteReadError::Database | RouteReadError::DirectoryUnavailable => {
            AppError::Internal("Route database operation failed".into())
        }
    }
}

/// The day of the query, today in Madrid when it is missing.
fn day(query: Result<Query<DayQuery>, QueryRejection>) -> Result<NaiveDate, AppError> {
    let Query(query) = query?;
    match query.date {
        None => Ok(domain::time::madrid_date(&Utc::now())),
        Some(text) => NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map_err(|_| AppError::InvalidRequest("The date must be YYYY-MM-DD".into())),
    }
}

async fn list(
    State(state): State<AppState>,
    _access: RequirePermission<ManageRoutes>,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AppError> {
    let date = day(query)?;
    let mut connection = state.database.acquire().await.map_err(database_error)?;
    load(&mut connection, date).await.map(Json)
}

/// Builds the proposed route of every vehicle that has an assignment and
/// parcels for the day. Asking again recalculates the proposed routes, which
/// picks up the parcels assigned since; confirmed routes are left as they are.
async fn propose(
    State(state): State<AppState>,
    access: RequirePermission<ManageRoutes>,
    query: Result<Query<DayQuery>, QueryRejection>,
) -> Result<Json<Vec<RouteView>>, AppError> {
    let date = day(query)?;
    let actor = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let records = route_plan::propose(&mut tx, date)
        .await
        .map_err(route_write_error)?;
    for record in records {
        audit::record(
            &mut tx,
            actor,
            record.action,
            record.entity,
            record.id,
            record.before,
            record.after,
        )
        .await?;
    }
    let routes = load(&mut tx, date).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(routes))
}

/// Reorders the stops of a proposed route and/or confirms it.
async fn edit(
    State(state): State<AppState>,
    access: RequirePermission<ManageRoutes>,
    path: Result<Path<i32>, PathRejection>,
    body: Result<Json<RouteEdit>, JsonRejection>,
) -> Result<Json<RouteView>, AppError> {
    let Path(id) = path?;
    let Json(edit) = body.map_err(|_| AppError::InvalidRequest("Invalid route edit".into()))?;
    let actor = access.employee.user_id;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let (confirm, records) = route_plan::edit(&mut tx, actor, id, edit)
        .await
        .map_err(route_write_error)?;
    for record in records {
        audit::record(
            &mut tx,
            actor,
            record.action,
            record.entity,
            record.id,
            record.before,
            record.after,
        )
        .await?;
    }
    let confirmed = if confirm {
        Some(who_drives(&mut tx, id).await?)
    } else {
        None
    };
    let view = load_one(&mut tx, id).await?;
    let actor_email: String =
        sqlx::query_scalar(&sql("SELECT email FROM {prefix}app_user WHERE id=?"))
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
    let confirmed_event = if let Some((vehicle, driver)) = confirmed {
        Some(
            state
                .events
                .stage(
                    &mut *tx,
                    Some(&actor_email),
                    DomainEvent::RouteConfirmed {
                        route_id: id as u64,
                        vehicle,
                        driver,
                    },
                )
                .await?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(database_error)?;
    if let Some(event) = confirmed_event {
        state.events.dispatch(event);
    }
    Ok(Json(view))
}

pub(crate) async fn depot(connection: &mut MySqlConnection) -> Result<Option<Point>, AppError> {
    route_plan::depot(connection)
        .await
        .map_err(route_write_error)
}

async fn who_drives(
    connection: &mut MySqlConnection,
    route_id: i32,
) -> Result<(String, String), AppError> {
    sqlx::query_as(&sql("SELECT v.plate_number,u.email FROM {prefix}route r
         JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id
         JOIN {prefix}vehicle v ON v.id=a.vehicle_id
         JOIN {prefix}driver d ON d.id=a.driver_id
         JOIN {prefix}app_user u ON u.id=d.user_id WHERE r.id=?"))
    .bind(route_id)
    .fetch_one(connection)
    .await
    .map_err(database_error)
}

const ROUTE_SELECT: &str = "SELECT r.id,CAST(r.status AS CHAR),CAST(a.assignment_date AS CHAR),
      v.id,v.plate_number,d.id,TRIM(CONCAT_WS(' ',u.name,u.last_name)),u.email
    FROM {prefix}route r
    JOIN {prefix}vehicle_assignment a ON a.id=r.assignment_id
    JOIN {prefix}vehicle v ON v.id=a.vehicle_id
    JOIN {prefix}driver d ON d.id=a.driver_id
    JOIN {prefix}app_user u ON u.id=d.user_id";

async fn load(
    connection: &mut MySqlConnection,
    date: NaiveDate,
) -> Result<Vec<RouteView>, AppError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!(
        "{ROUTE_SELECT} WHERE a.assignment_date=? AND r.status<>'closed' ORDER BY v.plate_number,r.id"
    )))
    .bind(date.to_string())
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    let ids: Vec<i32> = rows.iter().map(|row| row.0).collect();
    assemble(connection, rows, &ids)
        .await
        .map_err(route_read_error)
}

async fn load_one(connection: &mut MySqlConnection, id: i32) -> Result<RouteView, AppError> {
    let rows: Vec<RouteRow> = sqlx::query_as(&sql(&format!("{ROUTE_SELECT} WHERE r.id=?")))
        .bind(id)
        .fetch_all(&mut *connection)
        .await
        .map_err(database_error)?;
    assemble(connection, rows, &[id])
        .await
        .map_err(route_read_error)?
        .pop()
        .ok_or(AppError::NotFound("Route"))
}
