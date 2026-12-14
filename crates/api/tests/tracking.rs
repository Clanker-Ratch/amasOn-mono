//! Runs the tracking sockets on a real server, as the simulator and the panel use them.

use std::time::{Duration, Instant};

use api::jwt::{Jwt, Purpose};
use api::{AppState, app};
use chrono::{SubsecRound, Utc};
use domain::tracking::{AuthMessage, TrackingEvent, VehiclePosition};
use futures_util::{SinkExt, StreamExt};
use sqlx::mysql::MySqlPoolOptions;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Acceptance criterion of TRK-01.
const MAX_DELAY: Duration = Duration::from_secs(2);

async fn start_server() -> (String, AppState) {
    let database = MySqlPoolOptions::new()
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let state = AppState::new(Jwt::new(&[5; 32]).unwrap(), database);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(axum::serve(listener, app(state.clone())).into_future());
    (base, state)
}

async fn connect(base: &str, path: &str, token: &str) -> Socket {
    let (mut socket, _) = connect_async(format!("{base}{path}")).await.unwrap();
    let auth = serde_json::to_string(&AuthMessage {
        token: token.to_owned(),
    })
    .unwrap();
    socket.send(Message::text(auth)).await.unwrap();
    socket
}

/// The panel has no acknowledgement after the token, so wait until the
/// server has subscribed it before sending positions.
async fn wait_for_panels(state: &AppState, count: usize) {
    timeout(Duration::from_secs(5), async {
        while state.tracking.receiver_count() < count {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("panel subscribed");
}

async fn next_message(socket: &mut Socket) -> Message {
    timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("message before timeout")
        .expect("socket open")
        .expect("valid frame")
}

fn position(vehicle: &str, lat: f64) -> VehiclePosition {
    VehiclePosition {
        vehicle: vehicle.to_owned(),
        lat,
        lon: -4.4214,
        speed: 30.0,
        // The wire format has seconds precision, so compare whole seconds.
        timestamp: Utc::now().trunc_subsecs(0),
    }
}

async fn send_position(socket: &mut Socket, position: &VehiclePosition) {
    let json = serde_json::to_string(position).unwrap();
    socket.send(Message::text(json)).await.unwrap();
}

#[tokio::test]
async fn panel_receives_positions_in_under_two_seconds() {
    let (base, state) = start_server().await;
    let token = state.jwt.issue(1, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &token).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &token).await;

    let sent = position("van-1", 36.7213);
    let start = Instant::now();
    send_position(&mut van, &sent).await;
    let received = next_message(&mut panel).await;

    assert!(start.elapsed() < MAX_DELAY);
    let event: TrackingEvent = serde_json::from_str(received.to_text().unwrap()).unwrap();
    assert_eq!(event, TrackingEvent::Position(sent));
}

#[tokio::test]
async fn invalid_positions_are_dropped_without_closing_the_socket() {
    let (base, state) = start_server().await;
    let token = state.jwt.issue(1, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &token).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &token).await;

    van.send(Message::text("not json")).await.unwrap();
    send_position(&mut van, &position("van-1", 123.0)).await;
    let valid = position("van-2", 36.7);
    send_position(&mut van, &valid).await;

    // Only the valid position reaches the panel.
    let event: TrackingEvent =
        serde_json::from_str(next_message(&mut panel).await.to_text().unwrap()).unwrap();
    assert_eq!(event, TrackingEvent::Position(valid));
}

#[tokio::test]
async fn wrong_token_closes_both_sockets() {
    let (base, state) = start_server().await;

    for path in ["/ws/positions", "/ws/tracking"] {
        let mut socket = connect(&base, path, "wrong").await;
        match next_message(&mut socket).await {
            Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
            other => panic!("expected a close frame on {path}, got {other:?}"),
        }
    }
    assert_eq!(state.tracking.receiver_count(), 0);
}
