//! Real-time tracking sockets (ADR 0003) served by shipments-api: positions
//! in, the live panel and the driver alerts out. The first text message is
//! `{"token": ...}` and the service closes the socket if it is missing or
//! wrong. Permissions come from the token and the revocation cache, and
//! outside drivers from the directory read model, as in the other routes.

use std::time::Duration;

use axum::{
    Router,
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code},
    },
    response::Response,
    routing::get,
};
use domain::{
    events::{DomainEvent, EventEnvelope},
    jetstream::Broker,
    jwt::{AccountKind, Jwt, Purpose, Session},
    revocations::Revocations,
    tracking::{AuthMessage, RouteDeviation, TrackingEvent, VehiclePosition},
};
use sqlx::MySqlPool;
use tokio::{
    sync::broadcast::{self, error::RecvError},
    time::{Instant, sleep, timeout, timeout_at},
};

use super::{access::DRIVE_ROUTES, deviation::DeviationWatch, driver_alerts, service_events};

/// Time a client has to authenticate before the socket is closed.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Permission an employee needs to send positions, like the driver app.
const SEND_POSITIONS: &str = "tracking.positions.send";
/// Permission an employee needs to receive the live map.
const VIEW_TRACKING: &str = "tracking.view";
/// Positions are small JSON objects; anything bigger is not a position.
const MAX_MESSAGE_SIZE: usize = 4 * 1024;

#[derive(Clone)]
pub struct TrackingState {
    database: MySqlPool,
    jwt: Jwt,
    revocations: Revocations,
    panel: broadcast::Sender<TrackingEvent>,
    deviations: DeviationWatch,
    cancellations: broadcast::Sender<EventEnvelope>,
}

impl TrackingState {
    pub fn new(database: MySqlPool, jwt: Jwt, revocations: Revocations) -> Self {
        Self {
            database,
            jwt,
            revocations,
            panel: broadcast::channel(1024).0,
            deviations: DeviationWatch::default(),
            cancellations: broadcast::channel(256).0,
        }
    }

    /// Passes a cancellation to the connected driver apps. Tests and the
    /// JetStream consumer use it.
    pub fn notify(&self, envelope: EventEnvelope) {
        // Send only fails when no driver is connected, which is fine.
        drop(self.cancellations.send(envelope));
    }
}

pub fn routes<S: Clone + Send + Sync + 'static>(state: TrackingState) -> Router<S> {
    Router::new()
        .route("/ws/positions", get(positions))
        .route("/ws/tracking", get(tracking))
        .route("/ws/driver", get(driver))
        .with_state(state)
}

/// Feeds `/ws/driver` with the cancellations published on JetStream.
pub fn start(state: TrackingState, broker: Broker) {
    tokio::spawn(async move {
        loop {
            let _ = broker
                .consume("shipments-driver-alerts", "shipment.cancelled", |event| {
                    let state = state.clone();
                    async move {
                        state.notify(event.envelope);
                        Ok(())
                    }
                })
                .await;
            eprintln!("The driver alert consumer will reconnect");
            sleep(Duration::from_secs(2)).await;
        }
    });
}

async fn positions(ws: WebSocketUpgrade, State(state): State<TrackingState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| receive_positions(socket, state))
}

async fn tracking(ws: WebSocketUpgrade, State(state): State<TrackingState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| send_tracking(socket, state))
}

async fn driver(ws: WebSocketUpgrade, State(state): State<TrackingState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| send_driver_alerts(socket, state))
}

async fn receive_positions(mut socket: WebSocket, state: TrackingState) {
    let Some(session) = authenticate(&mut socket, &state, SEND_POSITIONS, true).await else {
        return;
    };
    let expires = Instant::now() + session.remaining();
    while let Ok(Some(Ok(message))) = timeout_at(expires, socket.recv()).await {
        let Message::Text(text) = message else {
            continue;
        };
        if state.revocations.rejects(&session) {
            reject(&mut socket).await;
            return;
        }
        // A bad message is dropped without closing the socket, so one faulty
        // reading does not cut the van off the map.
        match serde_json::from_str::<VehiclePosition>(&text) {
            Ok(mut position) => match position.validate() {
                Ok(()) => {
                    // The token decides, not the message.
                    position.simulated = session.purpose == Purpose::Simulator;
                    drop(state.panel.send(TrackingEvent::Position(position.clone())));
                    if let Some(deviation) =
                        state.deviations.check(&state.database, &position).await
                    {
                        announce(&state, deviation).await;
                    }
                }
                Err(error) => eprintln!("rejected position from {}: {error}", position.vehicle),
            },
            Err(error) => eprintln!("rejected malformed position: {error}"),
        }
    }
    if Instant::now() >= expires {
        reject(&mut socket).await;
    }
}

/// Tells the panel and stages the event, so alerts and the audit log follow it.
async fn announce(state: &TrackingState, deviation: RouteDeviation) {
    let staged = match state.database.acquire().await {
        Ok(mut connection) => service_events::stage(
            &mut connection,
            None,
            DomainEvent::VehicleDeviated {
                vehicle: deviation.vehicle.clone(),
                route_id: deviation.route_id,
                distance_m: deviation.distance_m,
            },
        )
        .await
        .is_ok(),
        Err(_) => false,
    };
    if !staged {
        eprintln!("Could not store a route deviation event");
    }
    drop(state.panel.send(TrackingEvent::Deviation(deviation)));
}

async fn send_tracking(mut socket: WebSocket, state: TrackingState) {
    let Some(session) = authenticate(&mut socket, &state, VIEW_TRACKING, false).await else {
        return;
    };
    let expiry = sleep(session.remaining());
    tokio::pin!(expiry);
    // Subscribe after authenticating so a rejected client never buffers events.
    let mut events = state.panel.subscribe();
    loop {
        tokio::select! {
            () = &mut expiry => {
                reject(&mut socket).await;
                return;
            }
            event = events.recv() => match event {
                Ok(event) => {
                    if state.revocations.rejects(&session) {
                        reject(&mut socket).await;
                        return;
                    }
                    let json = serde_json::to_string(&event)
                        .expect("tracking events serialize to JSON");
                    if socket.send(Message::text(json)).await.is_err() {
                        return;
                    }
                }
                // A slow panel skips old positions: the next ones replace them anyway.
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => continue,
            },
        }
    }
}

async fn send_driver_alerts(mut socket: WebSocket, state: TrackingState) {
    let Some(session) = authenticate(&mut socket, &state, DRIVE_ROUTES, false).await else {
        return;
    };
    let expiry = sleep(session.remaining());
    tokio::pin!(expiry);
    let mut events = state.cancellations.subscribe();
    loop {
        tokio::select! {
            () = &mut expiry => {
                reject(&mut socket).await;
                return;
            }
            event = events.recv() => match event {
                Ok(envelope) => {
                    if state.revocations.rejects(&session) {
                        reject(&mut socket).await;
                        return;
                    }
                    let alert = match driver_alerts::alert_for(&state.database, session.user_id, &envelope).await {
                        Ok(alert) => alert,
                        // The app reloads its route on every reconnect.
                        Err(error) => {
                            eprintln!("driver alert for user {} failed: {error}", session.user_id);
                            None
                        }
                    };
                    let Some(alert) = alert else { continue };
                    let json = serde_json::to_string(&alert).expect("driver alerts serialize to JSON");
                    if socket.send(Message::text(json)).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => continue,
            },
        }
    }
}

/// An access token needs an employee with `permission`, or an outside driver
/// for the driver app's sockets. A simulator token, which the authentication
/// service only issues to the simulator account, can send positions only.
async fn authenticate(
    socket: &mut WebSocket,
    state: &TrackingState,
    permission: &str,
    allow_simulator: bool,
) -> Option<Session> {
    let candidate = match timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<AuthMessage>(&text)
            .ok()
            .and_then(|auth| state.jwt.verify(&auth.token))
            .filter(|session| !state.revocations.rejects(session)),
        _ => None,
    };
    let allowed = match &candidate {
        Some(session) => match session.purpose {
            Purpose::Access if session.account == AccountKind::Employee => session
                .access_grant
                .as_ref()
                .is_some_and(|grant| grant.permissions.iter().any(|code| code == permission)),
            Purpose::Access => {
                matches!(permission, SEND_POSITIONS | DRIVE_ROUTES)
                    && outside_driver(&state.database, session.user_id).await
            }
            Purpose::Simulator => allow_simulator,
            Purpose::Refresh => false,
        },
        None => false,
    };
    if allowed {
        return candidate;
    }
    reject(socket).await;
    None
}

/// A collaborator or customer account that is an active driver in the
/// directory. A database error counts as a refusal.
async fn outside_driver(database: &MySqlPool, user_id: i32) -> bool {
    sqlx::query_scalar(&domain::tables::sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}shipment_user u
           JOIN {prefix}shipment_collaborator c ON c.user_id=u.user_id
           WHERE u.user_id=? AND u.active=1 AND c.active=1 AND c.driver=1)",
    ))
    .bind(user_id)
    .fetch_one(database)
    .await
    .unwrap_or(false)
}

async fn reject(socket: &mut WebSocket) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: close_code::POLICY,
            reason: "invalid or missing token".into(),
        })))
        .await;
}
