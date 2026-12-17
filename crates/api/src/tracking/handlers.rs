//! WebSocket handlers for the tracking module.
//!
//! The protocol is described in ADR 0003: the first text message is
//! `{"token": ...}` and the API closes the socket if it is missing or wrong.

use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::response::Response;
use domain::tracking::{AuthMessage, TrackingEvent, VehiclePosition};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use super::deviation;
use crate::{
    AppState,
    auth::EmployeeAccess,
    credentials::{active_employee, active_simulator},
    jwt::{Purpose, Session},
};

/// Time a client has to authenticate before the socket is closed, so idle
/// unauthenticated connections do not pile up.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// Permission an employee needs to send positions, like the driver app.
const SEND_POSITIONS: &str = "tracking.positions.send";
/// Permission an employee needs to receive the live map.
const VIEW_TRACKING: &str = "tracking.view";

/// Positions are small JSON objects; anything bigger is not a position.
const MAX_MESSAGE_SIZE: usize = 4 * 1024;

/// `GET /ws/positions`: the driver app and the simulator send positions.
pub async fn positions(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| receive_positions(socket, state))
}

/// `GET /ws/tracking`: the logistics panel receives the live events.
pub async fn tracking(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| send_tracking(socket, state))
}

async fn receive_positions(mut socket: WebSocket, state: AppState) {
    let Some(session) = authenticate(&mut socket, &state, SEND_POSITIONS, true).await else {
        return;
    };
    let expires = Instant::now() + session.remaining();

    while let Ok(Some(Ok(message))) = timeout_at(expires, socket.recv()).await {
        let Message::Text(text) = message else {
            // Pings are answered by axum; binary frames are not part of the protocol.
            continue;
        };
        if session.purpose == Purpose::Simulator
            && !matches!(
                active_simulator(&state.database, session.user_id).await,
                Ok(true)
            )
        {
            reject(&mut socket).await;
            return;
        }
        // A bad message is dropped without closing the socket, so one faulty
        // reading does not cut the van off the map.
        match serde_json::from_str::<VehiclePosition>(&text) {
            Ok(position) => match position.validate() {
                // Send only fails when no panel is connected, which is fine.
                Ok(()) => {
                    state
                        .tracking
                        .send(TrackingEvent::Position(position.clone()))
                        .ok();
                    if let Some(deviation) =
                        state.deviations.check(&state.database, &position).await
                    {
                        deviation::announce(&state.tracking, &state.events, deviation);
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

async fn send_tracking(mut socket: WebSocket, state: AppState) {
    let Some(session) = authenticate(&mut socket, &state, VIEW_TRACKING, false).await else {
        return;
    };
    let expiry = sleep(session.remaining());
    tokio::pin!(expiry);
    // Subscribe after authenticating so a rejected client never buffers events.
    let mut events = state.tracking.subscribe();

    loop {
        tokio::select! {
            () = &mut expiry => {
                reject(&mut socket).await;
                return;
            }
            event = events.recv() => match event {
                Ok(event) => {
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
            // Detects the panel closing; it sends nothing else after the token.
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => continue,
            },
        }
    }
}

/// An access JWT needs an active employee with `permission`. A simulator
/// JWT can send positions but cannot subscribe to the panel.
async fn authenticate(
    socket: &mut WebSocket,
    state: &AppState,
    permission: &str,
    allow_simulator: bool,
) -> Option<Session> {
    let candidate = match timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<AuthMessage>(&text)
            .ok()
            .and_then(|auth| state.jwt.verify(&auth.token)),
        _ => None,
    };
    if let Some(session) = candidate {
        match session.purpose {
            Purpose::Access => {
                if employee_allowed(state, session.user_id, permission).await {
                    return Some(session);
                }
            }
            Purpose::Simulator if allow_simulator => {
                if matches!(
                    active_simulator(&state.database, session.user_id).await,
                    Ok(true)
                ) {
                    return Some(session);
                }
            }
            _ => {}
        }
    }
    reject(socket).await;
    None
}

/// A database error counts as a refusal: the socket closes instead of
/// opening without a permission check.
async fn employee_allowed(state: &AppState, user_id: i32, permission: &str) -> bool {
    let allowed = match active_employee(&state.database, user_id).await {
        Ok(true) => EmployeeAccess { user_id }
            .allows(&state.database, permission)
            .await
            .map_err(|error| format!("{error:?}")),
        Ok(false) => Ok(false),
        Err(error) => Err(error.to_string()),
    };
    allowed.unwrap_or_else(|error| {
        eprintln!("tracking permission check failed: {error}");
        false
    })
}

async fn reject(socket: &mut WebSocket) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: close_code::POLICY,
            reason: "invalid or missing token".into(),
        })))
        .await;
}
