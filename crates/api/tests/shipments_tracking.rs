//! Runs the tracking sockets of shipments-api on a real server. They answer
//! as the monolith's (see `tracking.rs`), but permissions come from the
//! token's grant and outside drivers from the directory read model.

use std::env;
use std::time::Duration;

use api::jwt::{AccessGrant, AccountKind, Jwt, Purpose};
use chrono::{SubsecRound, Utc};
use domain::events::{DomainEvent, EventEnvelope};
use domain::revocations::Revocations;
use domain::tracking::{
    AuthMessage, CancelledShipment, DriverAlert, TrackingEvent, VehiclePosition,
};
use futures_util::{SinkExt, StreamExt};
use shipments_api::tracking::{TrackingState, routes};
use sqlx::MySqlPool;
use sqlx::mysql::MySqlPoolOptions;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const DRIVER: i32 = 2;
/// Collaborator accounts: an approved driver and one that is not.
const OUTSIDE_DRIVER: i32 = 4;
const OTHER_COLLABORATOR: i32 = 5;

async fn serve(database: MySqlPool) -> (String, TrackingState, Jwt) {
    let jwt = Jwt::new(&[6; 32]).unwrap();
    let state = TrackingState::new(database, jwt.clone(), Revocations::default());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    let app: axum::Router = routes(state.clone());
    tokio::spawn(axum::serve(listener, app).into_future());
    (base, state, jwt)
}

/// One connection holding temporary tables, so the test can share the CI
/// database with others and leave nothing behind.
async fn serve_with_directory() -> (String, TrackingState, Jwt) {
    let url = env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    let today = domain::time::madrid_date(&Utc::now());
    sqlx::raw_sql(&format!(
        "CREATE TEMPORARY TABLE dev_shipment_user (user_id INT PRIMARY KEY, active TINYINT(1));
         CREATE TEMPORARY TABLE dev_shipment_collaborator (
           collaborator_id INT PRIMARY KEY, user_id INT, active TINYINT(1), driver TINYINT(1));
         INSERT INTO dev_shipment_user VALUES (4, 1), (5, 1);
         INSERT INTO dev_shipment_collaborator VALUES (1, 4, 1, 1), (2, 5, 1, 0);
         CREATE TEMPORARY TABLE dev_driver (id INT PRIMARY KEY, user_id INT);
         CREATE TEMPORARY TABLE dev_vehicle_assignment (
           id INT PRIMARY KEY, driver_id INT, assignment_date DATE, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_route (id INT PRIMARY KEY, assignment_id INT, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_route_stop (
           id INT PRIMARY KEY, route_id INT, shipment_id INT, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_v_shipment (id INT PRIMARY KEY, qr_code VARCHAR(64));
         INSERT INTO dev_driver VALUES (1, {DRIVER});
         INSERT INTO dev_vehicle_assignment VALUES (1, 1, '{today}', 'confirmed');
         INSERT INTO dev_route VALUES (1, 1, 'in_progress');
         INSERT INTO dev_route_stop VALUES (1, 1, 10, 'pending');
         INSERT INTO dev_v_shipment VALUES (10, 'QR-10');"
    ))
    .execute(&database)
    .await
    .unwrap();
    serve(database).await
}

fn employee(jwt: &Jwt, user: i32, permissions: &[&str]) -> String {
    jwt.issue_access(
        user,
        AccountKind::Employee,
        AccessGrant {
            department_id: None,
            permissions: permissions.iter().map(|code| (*code).to_owned()).collect(),
        },
        domain::jwt::now(),
    )
    .unwrap()
}

fn collaborator(jwt: &Jwt, user: i32) -> String {
    jwt.issue_for(user, Purpose::Access, AccountKind::Collaborator)
        .unwrap()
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

async fn assert_closed(base: &str, path: &str, token: &str) {
    let mut socket = connect(base, path, token).await;
    let message = timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("message before timeout")
        .expect("socket open")
        .expect("valid frame");
    match message {
        Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
        other => panic!("expected a close frame on {path}, got {other:?}"),
    }
}

fn position(vehicle: &str) -> VehiclePosition {
    VehiclePosition {
        vehicle: vehicle.to_owned(),
        lat: 36.7213,
        lon: -4.4214,
        speed: 30.0,
        timestamp: Utc::now().trunc_subsecs(0),
        simulated: false,
    }
}

/// The panel has no acknowledgement after the token: send until it receives
/// `expected`, skipping copies of the earlier positions still in flight.
async fn position_reaches_panel(
    van: &mut Socket,
    panel: &mut Socket,
    sent: &VehiclePosition,
    expected: &VehiclePosition,
) {
    let json = serde_json::to_string(sent).unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            van.send(Message::text(json.clone())).await.unwrap();
            while let Ok(Some(Ok(message))) =
                timeout(Duration::from_millis(200), panel.next()).await
            {
                let event: TrackingEvent =
                    serde_json::from_str(message.to_text().unwrap()).unwrap();
                if event == TrackingEvent::Position(expected.clone()) {
                    return;
                }
            }
        }
    })
    .await
    .expect("position on the panel");
}

#[tokio::test]
async fn wrong_token_or_no_database_closes_every_socket() {
    let database = MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_secs(1))
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let (base, _, jwt) = serve(database).await;
    for path in ["/ws/positions", "/ws/tracking", "/ws/driver"] {
        assert_closed(&base, path, "wrong").await;
    }
    // A collaborator cannot be checked against a missing directory.
    assert_closed(&base, "/ws/positions", &collaborator(&jwt, OUTSIDE_DRIVER)).await;
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn sockets_follow_the_grant_and_the_directory() {
    let (base, state, jwt) = serve_with_directory().await;
    let viewer = employee(&jwt, 1, &["tracking.view"]);
    let driver = employee(&jwt, DRIVER, &["tracking.positions.send", "routes.drive"]);
    let nobody = employee(&jwt, 3, &[]);

    // Positions from an employee driver and an outside driver reach the panel.
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    let mut van = connect(&base, "/ws/positions", &driver).await;
    let sent = position("van-1");
    position_reaches_panel(&mut van, &mut panel, &sent, &sent).await;
    let mut outside = connect(&base, "/ws/positions", &collaborator(&jwt, OUTSIDE_DRIVER)).await;
    let sent = position("van-9");
    position_reaches_panel(&mut outside, &mut panel, &sent, &sent).await;

    // Simulator tokens send positions only, and they are marked simulated.
    let simulator = jwt.issue(99, Purpose::Simulator).unwrap();
    let mut simulated = connect(&base, "/ws/positions", &simulator).await;
    let sent = position("sim-1");
    let expected = VehiclePosition {
        simulated: true,
        ..sent.clone()
    };
    position_reaches_panel(&mut simulated, &mut panel, &sent, &expected).await;
    assert_closed(&base, "/ws/tracking", &simulator).await;

    for (token, path) in [
        (&driver, "/ws/tracking"),
        (&viewer, "/ws/positions"),
        (&viewer, "/ws/driver"),
        (&nobody, "/ws/tracking"),
        (&nobody, "/ws/positions"),
        (&nobody, "/ws/driver"),
    ] {
        assert_closed(&base, path, token).await;
    }
    let other = collaborator(&jwt, OTHER_COLLABORATOR);
    let outside_driver = collaborator(&jwt, OUTSIDE_DRIVER);
    assert_closed(&base, "/ws/positions", &other).await;
    assert_closed(&base, "/ws/driver", &other).await;
    assert_closed(&base, "/ws/tracking", &outside_driver).await;

    // The driver hears about a parcel of their route cancelled on the way.
    let mut app = connect(&base, "/ws/driver", &driver).await;
    let cancelled = |during_delivery| {
        EventEnvelope::new(
            DomainEvent::ShipmentCancelled {
                shipment_id: 10,
                during_delivery,
            },
            None,
            Utc::now(),
        )
    };
    state.notify(cancelled(false));
    let alert = timeout(Duration::from_secs(5), async {
        loop {
            state.notify(cancelled(true));
            if let Ok(Some(Ok(message))) = timeout(Duration::from_millis(200), app.next()).await {
                return message;
            }
        }
    })
    .await
    .expect("driver alert");
    let alert: DriverAlert = serde_json::from_str(alert.to_text().unwrap()).unwrap();
    assert_eq!(
        alert,
        DriverAlert::ShipmentCancelled(CancelledShipment {
            shipment_id: 10,
            qr_code: Some("QR-10".to_owned()),
        })
    );
}
