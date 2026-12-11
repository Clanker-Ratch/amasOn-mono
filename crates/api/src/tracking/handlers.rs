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
use tokio::time::timeout;

use crate::AppState;

/// Time a client has to authenticate before the socket is closed, so idle
/// unauthenticated connections do not pile up.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// Positions are small JSON objects; anything bigger is not a position.
const MAX_MESSAGE_SIZE: usize = 4 * 1024;

/// `GET /ws/posiciones`: the driver app and the simulator send positions.
pub async fn positions(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| receive_positions(socket, state))
}

/// `GET /ws/seguimiento`: the logistics panel receives the live events.
pub async fn tracking(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| send_tracking(socket, state))
}

async fn receive_positions(mut socket: WebSocket, state: AppState) {
    if !authenticate(&mut socket, &state).await {
        return;
    }

    while let Some(Ok(message)) = socket.recv().await {
        let Message::Text(text) = message else {
            // Pings are answered by axum; binary frames are not part of the protocol.
            continue;
        };
        // A bad message is dropped without closing the socket, so one faulty
        // reading does not cut the van off the map.
        match serde_json::from_str::<VehiclePosition>(&text) {
            Ok(position) => match position.validate() {
                // Send only fails when no panel is connected, which is fine.
                Ok(()) => drop(state.tracking.send(TrackingEvent::Position(position))),
                Err(error) => eprintln!("rejected position from {}: {error}", position.vehicle),
            },
            Err(error) => eprintln!("rejected malformed position: {error}"),
        }
    }
}

async fn send_tracking(mut socket: WebSocket, state: AppState) {
    if !authenticate(&mut socket, &state).await {
        return;
    }
    // Subscribe after authenticating so a rejected client never buffers events.
    let mut events = state.tracking.subscribe();

    loop {
        tokio::select! {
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

/// Reads the first message and checks the token. Closes the socket with a
/// policy violation and returns `false` when authentication fails.
async fn authenticate(socket: &mut WebSocket, state: &AppState) -> bool {
    let token = match timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<AuthMessage>(&text)
            .ok()
            .map(|auth| auth.token),
        _ => None,
    };
    if token.as_deref() == Some(&*state.tracking_token) {
        return true;
    }

    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: close_code::POLICY,
            reason: "invalid or missing token".into(),
        })))
        .await;
    false
}
