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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::TimeZone;

    use super::*;
    use crate::fleet::malaga_fleet;

    fn positions() -> Vec<VehiclePosition> {
        let at = Utc.with_ymd_and_hms(2026, 12, 18, 8, 0, 0).unwrap();
        snapshot(&malaga_fleet(), Duration::from_secs(30), 1.0, at)
    }

    /// A writer that fails after `limit` bytes, like a closed pipe.
    struct Failing {
        limit: usize,
    }

    impl Write for Failing {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.limit == 0 {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            let written = buf.len().min(self.limit);
            self.limit -= written;
            Ok(written)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn writes_one_json_object_per_vehicle_and_line() {
        let positions = positions();
        let mut out = Vec::new();
        write_lines(&mut out, &positions).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(text.ends_with('\n'));
        let parsed: Vec<VehiclePosition> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(parsed.len(), positions.len());
        for (read, sent) in parsed.iter().zip(&positions) {
            // serde_json may differ in the last digit of a float.
            assert_eq!(read.vehicle, sent.vehicle);
            assert_eq!(read.timestamp, sent.timestamp);
            assert!((read.lat - sent.lat).abs() < 1e-9);
            assert!((read.lon - sent.lon).abs() < 1e-9);
            assert!((read.speed - sent.speed).abs() < 1e-9);
        }
    }

    #[test]
    fn an_empty_fleet_writes_nothing() {
        let mut out = Vec::new();
        write_lines(&mut out, &[]).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn a_failing_output_stops_the_simulator_with_the_error() {
        let error = write_lines(&mut Failing { limit: 0 }, &positions()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        // Also when it breaks in the middle of the batch.
        let error = write_lines(&mut Failing { limit: 40 }, &positions()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn positions_carry_the_madrid_offset_and_the_agreed_fields() {
        let json: serde_json::Value = serde_json::from_str(&to_json(&positions()[0])).unwrap();
        let object = json.as_object().unwrap();
        for field in ["vehicle", "lat", "lon", "speed", "timestamp"] {
            assert!(object.contains_key(field), "missing {field}");
        }
        // 2026-12-18 08:00 UTC is 09:00 in Madrid (winter time, +01:00).
        assert!(object["timestamp"].as_str().unwrap().ends_with("+01:00"));
    }

    #[test]
    fn the_first_websocket_message_is_the_token_alone() {
        let json = to_json(&AuthMessage {
            token: "secret".into(),
        });
        assert_eq!(json, r#"{"token":"secret"}"#);
    }
}
