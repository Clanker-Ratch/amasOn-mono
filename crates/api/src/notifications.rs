//! Live notifications of the management web (ADR 0009, "Events in both
//! directions"): `GET /ws/notifications` pushes `{"type": ..., "id": ...}`
//! to each signed-in employee when something they may see changes, and the
//! web fetches the detail over REST. The socket carries no business data.
//!
//! The protocol follows ADR 0003: the first text message is
//! `{"token": ...}` and the API closes the socket with code 1008 when the
//! token is missing, wrong, expired or revoked.

use std::sync::Arc;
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
use domain::tracking::AuthMessage;
use serde::Serialize;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::{sleep, timeout};

use crate::{
    AppState,
    credentials::active_employee,
    jwt::{AccountKind, Purpose, Session},
};

/// Notifications kept for a socket that falls behind. They are tiny and
/// rare (one per alert or message), so this covers any realistic burst.
const CAPACITY: usize = 256;

/// Time a client has to send its token before the socket is closed.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// The client only sends its token; anything bigger is not one.
const MAX_MESSAGE_SIZE: usize = 4 * 1024;

/// What changed. The web maps each type to the view it refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NotificationKind {
    /// A new row of `alert` for the user: `id` is that alert.
    #[serde(rename = "alert.created")]
    AlertCreated,
    /// A message reached the user's inbox: `id` is the message.
    #[serde(rename = "mail.received")]
    MailReceived,
}

/// What a socket sends. It only names the record: the web reads it over REST
/// with the user's own permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Notification {
    #[serde(rename = "type")]
    pub kind: NotificationKind,
    pub id: u64,
}

/// A notification and the only user who receives it.
#[derive(Debug)]
struct Addressed {
    user_id: i32,
    notification: Notification,
}

/// Fan-out of notifications to the open sockets. Cloning it is cheap and
/// every clone reaches the same sockets.
#[derive(Clone)]
pub struct Notifications {
    sender: broadcast::Sender<Arc<Addressed>>,
}

impl Notifications {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        Self { sender }
    }

    /// Tells `user_id` that something changed. Call it after the change is
    /// committed, so the web never asks for a record that is not there yet.
    /// It never fails: a user without an open socket sees the change the
    /// next time the page loads.
    pub fn notify(&self, user_id: i32, kind: NotificationKind, id: u64) {
        let _ = self.sender.send(Arc::new(Addressed {
            user_id,
            notification: Notification { kind, id },
        }));
    }

    /// Open subscriptions, for tests that must wait for a socket to listen.
    pub fn listeners(&self) -> usize {
        self.sender.receiver_count()
    }

    /// Receives every notification of `user_id` sent from now on.
    pub fn subscribe(&self, user_id: i32) -> Subscription {
        Subscription {
            user_id,
            receiver: self.sender.subscribe(),
        }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self::new()
    }
}

/// The notifications of one user.
pub struct Subscription {
    user_id: i32,
    receiver: broadcast::Receiver<Arc<Addressed>>,
}

/// Why [`Subscription::next`] returned no notification.
#[derive(Debug, PartialEq, Eq)]
pub enum Missed {
    /// Some were dropped because the socket was too slow: the web must
    /// reload what it shows.
    Lagged,
    Closed,
}

impl Subscription {
    pub async fn next(&mut self) -> Result<Notification, Missed> {
        loop {
            match self.receiver.recv().await {
                Ok(addressed) if addressed.user_id == self.user_id => {
                    return Ok(addressed.notification);
                }
                Ok(_) => continue,
                Err(RecvError::Lagged(_)) => return Err(Missed::Lagged),
                Err(RecvError::Closed) => return Err(Missed::Closed),
            }
        }
    }
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/ws/notifications", get(notifications))
}

/// `GET /ws/notifications`: the management web of a signed-in employee.
async fn notifications(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| send_notifications(socket, state))
}

async fn send_notifications(mut socket: WebSocket, state: AppState) {
    let Some(session) = authenticate(&mut socket, &state).await else {
        return;
    };
    let expiry = sleep(session.remaining());
    tokio::pin!(expiry);
    // Subscribe after authenticating so a rejected client never buffers anything.
    let mut notifications = state.events.notifications().subscribe(session.user_id);

    loop {
        tokio::select! {
            () = &mut expiry => {
                reject(&mut socket).await;
                return;
            }
            next = notifications.next() => match next {
                Ok(notification) => {
                    if state.events.revocations().rejects(&session) {
                        reject(&mut socket).await;
                        return;
                    }
                    let json = serde_json::to_string(&notification)
                        .expect("notifications serialize to JSON");
                    if socket.send(Message::text(json)).await.is_err() {
                        return;
                    }
                }
                // Closing makes the web reconnect and reload what it shows,
                // which is how it recovers any notification it missed.
                Err(Missed::Lagged) => {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
                Err(Missed::Closed) => return,
            },
            // Detects the page closing; it sends nothing else after the token.
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => continue,
            },
        }
    }
}

/// Any active employee or administrator may open the socket: what reaches
/// it is already addressed to them, and the detail is read over REST with
/// the usual permission checks.
async fn authenticate(socket: &mut WebSocket, state: &AppState) -> Option<Session> {
    let session = match timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<AuthMessage>(&text)
            .ok()
            .and_then(|auth| state.jwt.verify(&auth.token)),
        _ => None,
    };
    if let Some(session) = session
        && session.purpose == Purpose::Access
        && session.account == AccountKind::Employee
        && !state.events.revocations().rejects(&session)
    {
        // A database error counts as a refusal: the web retries later.
        match active_employee(&state.database, session.user_id).await {
            Ok(true) => return Some(session),
            Ok(false) => {}
            Err(error) => eprintln!("notification socket check failed: {error}"),
        }
    }
    reject(socket).await;
    None
}

async fn reject(socket: &mut WebSocket) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: close_code::POLICY,
            reason: "invalid or missing token".into(),
        })))
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_notification_only_names_the_record() {
        let notification = Notification {
            kind: NotificationKind::MailReceived,
            id: 42,
        };
        assert_eq!(
            serde_json::to_value(notification).unwrap(),
            json!({"type": "mail.received", "id": 42})
        );
        assert_eq!(
            serde_json::to_value(NotificationKind::AlertCreated).unwrap(),
            json!("alert.created")
        );
    }

    #[tokio::test]
    async fn each_user_only_receives_their_own() {
        let hub = Notifications::new();
        let mut first = hub.subscribe(1);
        let mut second = hub.subscribe(2);

        hub.notify(2, NotificationKind::AlertCreated, 7);
        hub.notify(1, NotificationKind::MailReceived, 8);

        assert_eq!(
            first.next().await,
            Ok(Notification {
                kind: NotificationKind::MailReceived,
                id: 8
            })
        );
        assert_eq!(
            second.next().await,
            Ok(Notification {
                kind: NotificationKind::AlertCreated,
                id: 7
            })
        );
    }

    #[tokio::test]
    async fn a_slow_socket_is_told_it_missed_some() {
        let hub = Notifications::new();
        let mut slow = hub.subscribe(1);
        for id in 0..=CAPACITY as u64 {
            hub.notify(1, NotificationKind::AlertCreated, id);
        }
        assert_eq!(slow.next().await, Err(Missed::Lagged));
    }

    #[tokio::test]
    async fn notifying_without_sockets_is_not_an_error() {
        Notifications::new().notify(1, NotificationKind::MailReceived, 1);
    }
}
