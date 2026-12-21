//! Employee permission checks use the JWT and the local revocation cutoff.

use std::time::Duration;

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use domain::{
    events::EventEnvelope,
    http::ApiErrorBody,
    jetstream::{Broker, BrokerError},
    jwt::{ACCESS_SECONDS, AccountKind, Jwt, Purpose, Session},
    revocations::Revocations,
    shipment::Rate,
    tables::sql,
    time::database_to_madrid,
};
use serde_json::{Value, json};
use sqlx::MySqlPool;

#[derive(Clone)]
pub(super) struct AccessState {
    pub(super) database: MySqlPool,
    jwt: Jwt,
    revocations: Revocations,
}

pub async fn start(database: &MySqlPool, broker: Broker) -> Result<Revocations, BrokerError> {
    let revocations = Revocations::default();
    let recent: Vec<(String, String, String)> = sqlx::query_as(&sql(
        "SELECT type, CAST(data AS CHAR), CAST(occurred_at AS CHAR)
         FROM {prefix}event WHERE type IN ('user.disabled','permissions.changed')
         AND occurred_at >= TIMESTAMPADD(SECOND,-?,UTC_TIMESTAMP(3))",
    ))
    .bind(ACCESS_SECONDS as i64)
    .fetch_all(database)
    .await?;
    for (kind, data, at) in recent {
        let envelope: EventEnvelope = serde_json::from_value(json!({
            "type":kind, "data":serde_json::from_str::<Value>(&data)?,
            "actor":null, "occurred_at":database_to_madrid(&at)?
        }))?;
        revocations.apply(&envelope);
    }

    for kind in ["user.disabled", "permissions.changed"] {
        let broker = broker.clone();
        let revocations = revocations.clone();
        tokio::spawn(async move {
            loop {
                let _ = broker
                    .consume("shipments-access", kind, |event| {
                        let revocations = revocations.clone();
                        async move {
                            revocations.apply(&event.envelope);
                            Ok(())
                        }
                    })
                    .await;
                eprintln!("The shipment access consumer will reconnect");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
    Ok(revocations)
}

pub fn routes<S: Clone + Send + Sync + 'static>(
    database: MySqlPool,
    jwt: Jwt,
    revocations: Revocations,
) -> Router<S> {
    Router::new()
        .route("/api/v1/rates", get(rates))
        .route(
            "/api/v1/shipments",
            get(super::listing::list).post(super::create::create),
        )
        .route("/api/v1/shipments/{id}", get(super::detail::get_one))
        .route(
            "/api/v1/shipments/{id}/status",
            patch(super::status::update),
        )
        .route("/api/v1/shipments/{id}/cancel", post(super::status::cancel))
        .route(
            "/api/v1/shipments/{id}/return",
            post(super::returns::create),
        )
        .route(
            "/api/v1/driver/returns",
            get(super::returns::waiting_pickups),
        )
        .route("/api/v1/shipments/{id}/label", get(super::label::handler))
        .route(
            "/api/v1/driver/todays-route",
            get(super::driver_route::todays_route),
        )
        .route(
            "/api/v1/driver/todays-route/start",
            post(super::driver_route::start),
        )
        .route(
            "/api/v1/driver/todays-route/stops/{id}/close",
            post(super::driver_route::close_stop),
        )
        .route(
            "/api/v1/pickup-point/parcels",
            get(super::pickup_point::parcels),
        )
        .route(
            "/api/v1/pickup-point/handover",
            post(super::pickup_point::handover),
        )
        .route("/api/v1/warehouse/scan", post(super::warehouse::scan))
        .route(
            "/api/v1/warehouse/shipments/{id}/assignment",
            post(super::warehouse::assign),
        )
        .route("/api/v1/routes", get(super::route_read::list))
        .route("/api/v1/routes/propose", post(super::route_write::propose))
        .route("/api/v1/routes/{id}", patch(super::route_write::edit))
        .with_state(AccessState {
            database,
            jwt,
            revocations,
        })
}

async fn rates(
    State(state): State<AccessState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Rate>>, AccessError> {
    state.require_employee(&headers, "shipments.manage")?;
    super::rates::available(&state.database, None)
        .await
        .map(Json)
        .map_err(|_| AccessError::Internal)
}

impl AccessState {
    pub(super) fn require_employee(
        &self,
        headers: &HeaderMap,
        permission: &str,
    ) -> Result<i32, AccessError> {
        let (user_id, permissions) = self.employee(headers)?;
        if permissions.iter().any(|code| code == permission) {
            Ok(user_id)
        } else {
            Err(AccessError::Forbidden)
        }
    }

    /// The employee's user ID and the permissions their token grants.
    pub(super) fn employee(&self, headers: &HeaderMap) -> Result<(i32, Vec<String>), AccessError> {
        let session = self.session(headers)?;
        if session.account != AccountKind::Employee {
            return Err(AccessError::Forbidden);
        }
        let grant = session.access_grant.ok_or(AccessError::Unauthenticated)?;
        Ok((session.user_id, grant.permissions))
    }

    /// A driver: an employee with `routes.drive`, or a collaborator or
    /// customer account linked to an active driver in the directory.
    pub(super) async fn driver(&self, headers: &HeaderMap) -> Result<i32, AccessError> {
        let session = self.session(headers)?;
        if session.account == AccountKind::Employee {
            let grant = session.access_grant.ok_or(AccessError::Unauthenticated)?;
            return if grant.permissions.iter().any(|code| code == DRIVE_ROUTES) {
                Ok(session.user_id)
            } else {
                Err(AccessError::Forbidden)
            };
        }
        let (user_active, driver): (Option<bool>, bool) = sqlx::query_as(&sql(
            "SELECT (SELECT active FROM {prefix}shipment_user WHERE user_id=?),
                    EXISTS(SELECT 1 FROM {prefix}shipment_collaborator
                           WHERE user_id=? AND active=1 AND driver=1)",
        ))
        .bind(session.user_id)
        .bind(session.user_id)
        .fetch_one(&self.database)
        .await
        .map_err(|_| AccessError::Internal)?;
        match (user_active, driver) {
            (None, _) => Err(AccessError::DirectoryUnavailable),
            (Some(false), _) => Err(AccessError::Unauthenticated),
            (Some(true), false) => Err(AccessError::Forbidden),
            (Some(true), true) => Ok(session.user_id),
        }
    }

    /// The account of a pickup point: an employee or a collaborator. A
    /// customer gets 403; whether it runs a point is checked by the caller.
    pub(super) fn point_user(&self, headers: &HeaderMap) -> Result<i32, AccessError> {
        let session = self.session(headers)?;
        match session.account {
            AccountKind::Employee | AccountKind::Collaborator => Ok(session.user_id),
            AccountKind::Customer => Err(AccessError::Forbidden),
        }
    }

    fn session(&self, headers: &HeaderMap) -> Result<Session, AccessError> {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .and_then(|(_, token)| self.jwt.verify(token))
            .filter(|session| {
                session.purpose == Purpose::Access && !self.revocations.rejects(session)
            })
            .ok_or(AccessError::Unauthenticated)
    }
}

/// Permission of the driver app: today's route, its stops and the returns.
pub(super) const DRIVE_ROUTES: &str = "routes.drive";

pub(super) enum AccessError {
    Unauthenticated,
    Forbidden,
    Internal,
    InvalidRequest(&'static str),
    Conflict {
        code: &'static str,
        message: &'static str,
    },
    DirectoryUnavailable,
    NotFound(&'static str),
    Unprocessable {
        code: &'static str,
        message: &'static str,
    },
    RouteWrite(super::route_plan::WriteError),
}

impl IntoResponse for AccessError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            Self::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHENTICATED",
                "Authentication required",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "PERMISSION_DENIED",
                "Permission denied",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                "internal error",
            ),
            Self::InvalidRequest(message) => (StatusCode::BAD_REQUEST, "INVALID_REQUEST", *message),
            Self::DirectoryUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "SHIPMENTS_DIRECTORY_NOT_READY",
                "Shipment directory is still synchronising",
            ),
            Self::NotFound(entity) => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(ApiErrorBody {
                        code: "NOT_FOUND",
                        message: format!("{entity} not found"),
                    }),
                )
                    .into_response();
            }
            Self::Conflict { code, message } => (StatusCode::CONFLICT, *code, *message),
            Self::Unprocessable { code, message } => {
                (StatusCode::UNPROCESSABLE_ENTITY, *code, *message)
            }
            Self::RouteWrite(error) => match error {
                super::route_plan::WriteError::InvalidRequest(message) => {
                    (StatusCode::BAD_REQUEST, "INVALID_REQUEST", message.as_str())
                }
                super::route_plan::WriteError::Conflict { code, message } => {
                    (StatusCode::CONFLICT, *code, *message)
                }
                super::route_plan::WriteError::NotFound(_) => {
                    (StatusCode::NOT_FOUND, "NOT_FOUND", "Route not found")
                }
                super::route_plan::WriteError::Database
                | super::route_plan::WriteError::Internal(_) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "internal error",
                ),
            },
        };
        (
            status,
            Json(ApiErrorBody {
                code,
                message: message.into(),
            }),
        )
            .into_response()
    }
}
