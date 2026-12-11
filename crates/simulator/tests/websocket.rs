//! Runs the simulator against a local WebSocket server.

use std::collections::BTreeSet;
use std::time::Duration;

use domain::tracking::{AuthMessage, VehiclePosition};
use futures_util::StreamExt;
use simulator::fleet::malaga_fleet;
use simulator::output::{Output, run};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_tungstenite::accept_async;

#[tokio::test]
async fn authenticates_then_sends_every_van_on_each_tick() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let output = Output::WebSocket {
        url,
        token: "test-token".to_owned(),
    };
    let simulator =
        tokio::spawn(
            async move { run(&malaga_fleet(), 1.0, Duration::from_millis(50), output).await },
        );

    let (stream, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut socket = accept_async(stream).await.unwrap();
    let mut next_text = async || {
        let message = timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        message.into_text().unwrap().to_string()
    };

    let auth: AuthMessage = serde_json::from_str(&next_text().await).unwrap();
    assert_eq!(auth.token, "test-token");

    // Two ticks: every van appears once per tick.
    for _ in 0..2 {
        let mut vehicles = BTreeSet::new();
        for _ in 0..10 {
            let position: VehiclePosition = serde_json::from_str(&next_text().await).unwrap();
            vehicles.insert(position.vehicle);
        }
        assert_eq!(vehicles.len(), 10);
    }

    simulator.abort();
}
