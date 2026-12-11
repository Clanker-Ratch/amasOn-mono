//! Sends the fleet positions on every tick, to a WebSocket or to stdout.

use std::io::{self, Write};
use std::time::Duration;

use chrono::Utc;
use domain::tracking::{AuthMessage, VehiclePosition};
use futures_util::SinkExt;
use tokio::net::TcpStream;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::fleet::{Van, snapshot};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Where the positions go.
pub enum Output {
    /// One JSON object per line, to try the simulator without the API.
    Stdout,
    WebSocket {
        url: String,
        token: String,
    },
}

/// Sends the positions of the whole fleet every `interval` until stdout fails.
///
/// WebSocket errors never stop the simulator: it logs them and connects again
/// on the next tick, so it survives API restarts during a demo.
pub async fn run(fleet: &[Van], speed: f64, interval: Duration, output: Output) -> io::Result<()> {
    let start = Instant::now();
    let mut ticker = tokio::time::interval(interval);
    // After a slow reconnect, send the current state once instead of a burst.
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut socket = None;

    loop {
        ticker.tick().await;
        let positions = snapshot(fleet, start.elapsed(), speed, Utc::now());

        match &output {
            Output::Stdout => write_lines(&mut io::stdout().lock(), &positions)?,
            Output::WebSocket { url, token } => {
                if socket.is_none() {
                    match connect(url, token).await {
                        Ok(connected) => socket = Some(connected),
                        Err(error) => {
                            eprintln!("could not connect to {url}: {error}");
                            continue;
                        }
                    }
                }
                if let Some(connected) = socket.as_mut()
                    && let Err(error) = send(connected, &positions).await
                {
                    eprintln!("connection to {url} lost: {error}");
                    socket = None;
                }
            }
        }
    }
}

/// Opens the WebSocket and authenticates with the token as the first message.
async fn connect(url: &str, token: &str) -> Result<Socket, tungstenite::Error> {
    let (mut socket, _) = connect_async(url).await?;
    socket
        .send(Message::text(to_json(&AuthMessage {
            token: token.to_owned(),
        })))
        .await?;
    Ok(socket)
}

/// One text message per position, flushed together.
async fn send(
    socket: &mut Socket,
    positions: &[VehiclePosition],
) -> Result<(), tungstenite::Error> {
    for position in positions {
        socket.feed(Message::text(to_json(position))).await?;
    }
    socket.flush().await
}

fn write_lines(out: &mut impl Write, positions: &[VehiclePosition]) -> io::Result<()> {
    for position in positions {
        writeln!(out, "{}", to_json(position))?;
    }
    out.flush()
}

fn to_json(value: &impl serde::Serialize) -> String {
    // Plain structs of strings, numbers and dates always serialize.
    serde_json::to_string(value).expect("tracking messages serialize to JSON")
}
