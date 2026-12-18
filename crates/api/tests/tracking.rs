//! Runs the tracking sockets on a real server, as the simulator and the panel use them.

use std::env;
use std::time::{Duration, Instant};

use api::jwt::{AccountKind, Jwt, Purpose};
use api::{AppState, app};
use chrono::{SubsecRound, Utc};
use domain::events::DomainEvent;
use domain::tracking::{
    AuthMessage, CancelledShipment, DriverAlert, TrackingEvent, VehiclePosition,
};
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

/// Employees of the database-backed tests: one per permission, and one with none.
const VIEWER: i32 = 1;
const DRIVER: i32 = 2;
const NO_PERMISSION: i32 = 3;
/// Collaborators: one approved as a driver and one that is not.
const OUTSIDE_DRIVER: i32 = 4;
const OTHER_COLLABORATOR: i32 = 5;

async fn start_server() -> (String, AppState) {
    // Short wait, so a check that reaches the missing database fails fast.
    let database = MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_secs(1))
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    serve(database).await
}

/// Starts the server on one connection that holds temporary tables, so these
/// tests can share the CI database with others and leave nothing behind.
async fn start_server_with_employees() -> (String, AppState) {
    let url = env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (
           id INT PRIMARY KEY, type VARCHAR(20) NOT NULL, active TINYINT(1) NOT NULL, department_id INT);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT);
         CREATE TEMPORARY TABLE dev_v_collaborator (id INT PRIMARY KEY, user_id INT, active TINYINT(1), is_driver INT);
         INSERT INTO dev_app_user VALUES (1, 'employee', 1, NULL), (2, 'employee', 1, NULL), (3, 'employee', 1, NULL),
           (4, 'collaborator', 1, NULL), (5, 'collaborator', 1, NULL);
         INSERT INTO dev_v_collaborator VALUES (1, 4, 1, 1), (2, 5, 1, 0);
         INSERT INTO dev_role VALUES (1, NULL), (2, NULL);
         INSERT INTO dev_user_role VALUES (1, 1), (2, 2);
         INSERT INTO dev_permission VALUES (1, 'tracking.view', NULL), (2, 'tracking.positions.send', NULL),
           (3, 'routes.drive', NULL);
         INSERT INTO dev_role_permission VALUES (1, 1), (2, 2), (2, 3);",
    )
    .execute(&database)
    .await
    .unwrap();
    serve(database).await
}

async fn serve(database: sqlx::MySqlPool) -> (String, AppState) {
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
        simulated: false,
    }
}

async fn send_position(socket: &mut Socket, position: &VehiclePosition) {
    let json = serde_json::to_string(position).unwrap();
    socket.send(Message::text(json)).await.unwrap();
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn panel_receives_positions_in_under_two_seconds() {
    let (base, state) = start_server_with_employees().await;
    let viewer = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let driver = state.jwt.issue(DRIVER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &driver).await;

    let sent = position("van-1", 36.7213);
    let start = Instant::now();
    send_position(&mut van, &sent).await;
    let received = next_message(&mut panel).await;

    assert!(start.elapsed() < MAX_DELAY);
    let event: TrackingEvent = serde_json::from_str(received.to_text().unwrap()).unwrap();
    assert_eq!(event, TrackingEvent::Position(sent));
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn invalid_positions_are_dropped_without_closing_the_socket() {
    let (base, state) = start_server_with_employees().await;
    let viewer = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let driver = state.jwt.issue(DRIVER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &driver).await;

    van.send(Message::text("not json")).await.unwrap();
    send_position(&mut van, &position("van-1", 123.0)).await;
    let valid = position("van-2", 36.7);
    send_position(&mut van, &valid).await;

    // Only the valid position reaches the panel.
    let event: TrackingEvent =
        serde_json::from_str(next_message(&mut panel).await.to_text().unwrap()).unwrap();
    assert_eq!(event, TrackingEvent::Position(valid));
}

/// A route along latitude 36.72 and a position `lat` degrees of latitude
/// away from it, at `seconds` after the start of the drive.
fn position_at(
    vehicle: &str,
    lat: f64,
    start: chrono::DateTime<Utc>,
    seconds: i64,
) -> VehiclePosition {
    VehiclePosition {
        vehicle: vehicle.to_owned(),
        lat,
        lon: -4.425,
        speed: 30.0,
        timestamp: start + chrono::Duration::seconds(seconds),
        simulated: false,
    }
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn panel_receives_one_alarm_when_a_van_stays_off_its_route() {
    let (base, state) = start_server_with_employees().await;
    let today = domain::time::madrid_date(&Utc::now());
    // The tables of the route module, as in docs/data-model.md.
    sqlx::raw_sql(&format!(
        "CREATE TEMPORARY TABLE dev_vehicle (id INT PRIMARY KEY, plate_number VARCHAR(10));
         CREATE TEMPORARY TABLE dev_v_route (
           id INT PRIMARY KEY, vehicle_id INT, route_date DATE, status VARCHAR(20),
           deviation_threshold_m INT, route_geometry LONGTEXT);
         INSERT INTO dev_vehicle VALUES (1, 'van-3');
         INSERT INTO dev_v_route VALUES (7, 1, '{today}', 'in_progress', 2000,
           '{{\"type\":\"LineString\",\"coordinates\":[[-4.45,36.72],[-4.40,36.72]]}}');"
    ))
    .execute(&state.database)
    .await
    .unwrap();
    let viewer = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let driver = state.jwt.issue(DRIVER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &driver).await;
    let start = Utc::now().trunc_subsecs(0);

    // 0.03 degrees of latitude is about 3.3 km from the route: over the
    // 2 km threshold, but it takes more than 2 minutes to become an alarm.
    for seconds in [0, 60, 130] {
        send_position(&mut van, &position_at("van-3", 36.75, start, seconds)).await;
    }
    // The last position and the one that follows are only positions again.
    send_position(&mut van, &position_at("van-3", 36.75, start, 140)).await;

    let mut alarms = Vec::new();
    let mut positions = 0;
    for _ in 0..5 {
        let event: TrackingEvent =
            serde_json::from_str(next_message(&mut panel).await.to_text().unwrap()).unwrap();
        match event {
            TrackingEvent::Position(_) => positions += 1,
            TrackingEvent::Deviation(deviation) => alarms.push(deviation),
        }
    }
    assert_eq!(positions, 4);
    assert_eq!(alarms.len(), 1);
    assert_eq!((alarms[0].route_id, alarms[0].threshold_m), (7, 2000));
    assert!(
        (3200..3400).contains(&alarms[0].distance_m),
        "{}",
        alarms[0].distance_m
    );
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn no_alarm_for_a_van_without_a_route_or_close_to_it() {
    let (base, state) = start_server_with_employees().await;
    let viewer = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let driver = state.jwt.issue(DRIVER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &driver).await;
    let start = Utc::now().trunc_subsecs(0);

    // The route tables do not exist here: the vehicle has no route.
    for seconds in [0, 200] {
        send_position(&mut van, &position_at("van-9", 36.75, start, seconds)).await;
    }
    for _ in 0..2 {
        let event: TrackingEvent =
            serde_json::from_str(next_message(&mut panel).await.to_text().unwrap()).unwrap();
        assert!(matches!(event, TrackingEvent::Position(_)));
    }
    assert!(
        timeout(Duration::from_millis(300), panel.next())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn wrong_token_closes_every_socket() {
    let (base, state) = start_server().await;

    for path in ["/ws/positions", "/ws/tracking", "/ws/driver"] {
        let mut socket = connect(&base, path, "wrong").await;
        match next_message(&mut socket).await {
            Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
            other => panic!("expected a close frame on {path}, got {other:?}"),
        }
    }
    assert_eq!(state.tracking.receiver_count(), 0);
}

/// An outside driver, a collaborator approved as a driver, uses the driver
/// app's sockets with no role; another collaborator and the panel's socket are
/// closed on it.
#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn outside_driver_uses_the_driver_sockets() {
    let (base, state) = start_server_with_employees().await;
    let token = |user| {
        state
            .jwt
            .issue_for(user, Purpose::Access, AccountKind::Collaborator)
            .unwrap()
    };

    let viewer = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &viewer).await;
    wait_for_panels(&state, 1).await;
    let mut van = connect(&base, "/ws/positions", &token(OUTSIDE_DRIVER)).await;
    let sent = position("van-9", 36.7213);
    send_position(&mut van, &sent).await;
    let received = next_message(&mut panel).await;
    let event: TrackingEvent = serde_json::from_str(received.to_text().unwrap()).unwrap();
    assert_eq!(event, TrackingEvent::Position(sent));

    for (user, path) in [
        (OUTSIDE_DRIVER, "/ws/tracking"),
        (OTHER_COLLABORATOR, "/ws/positions"),
        (OTHER_COLLABORATOR, "/ws/driver"),
    ] {
        let mut socket = connect(&base, path, &token(user)).await;
        match next_message(&mut socket).await {
            Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
            other => panic!("expected a close frame for {user} on {path}, got {other:?}"),
        }
    }
    let mut alerts = connect(&base, "/ws/driver", &token(OUTSIDE_DRIVER)).await;
    assert!(
        timeout(Duration::from_millis(300), alerts.next())
            .await
            .is_err(),
        "an outside driver keeps its alert socket open"
    );
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn each_socket_needs_its_own_permission() {
    let (base, state) = start_server_with_employees().await;

    // The driver cannot watch the map, the viewer cannot send positions,
    // and an employee with no role can do neither.
    for (employee, path) in [
        (DRIVER, "/ws/tracking"),
        (VIEWER, "/ws/positions"),
        (NO_PERMISSION, "/ws/tracking"),
        (NO_PERMISSION, "/ws/positions"),
        (VIEWER, "/ws/driver"),
        (NO_PERMISSION, "/ws/driver"),
    ] {
        let token = state.jwt.issue(employee, Purpose::Access).unwrap();
        let mut socket = connect(&base, path, &token).await;
        match next_message(&mut socket).await {
            Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
            other => panic!("expected a close frame for {employee} on {path}, got {other:?}"),
        }
    }
    assert_eq!(state.tracking.receiver_count(), 0);
}

#[tokio::test]
async fn sockets_close_when_the_permission_cannot_be_checked() {
    // No database behind this server: a valid token must still not open a socket.
    let (base, state) = start_server().await;
    let token = state.jwt.issue(VIEWER, Purpose::Access).unwrap();
    let mut panel = connect(&base, "/ws/tracking", &token).await;
    match next_message(&mut panel).await {
        Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy),
        other => panic!("expected a close frame, got {other:?}"),
    }
    assert_eq!(state.tracking.receiver_count(), 0);
}

fn cancel(shipment_id: u64, during_delivery: bool) -> DomainEvent {
    DomainEvent::ShipmentCancelled {
        shipment_id,
        during_delivery,
    }
}

async fn next_alert(socket: &mut Socket) -> DriverAlert {
    serde_json::from_str(next_message(socket).await.to_text().unwrap()).unwrap()
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn driver_gets_an_alert_only_for_parcels_of_their_route_cancelled_on_the_way() {
    let (base, state) = start_server_with_employees().await;
    let today = domain::time::madrid_date(&Utc::now());
    // The DRIVER carries shipments 10 and 11; shipment 20 is on another
    // driver's route, and 12 was moved from the DRIVER's route to another one.
    sqlx::raw_sql(&format!(
        "CREATE TEMPORARY TABLE dev_driver (id INT PRIMARY KEY, user_id INT);
         CREATE TEMPORARY TABLE dev_vehicle_assignment (
           id INT PRIMARY KEY, driver_id INT, assignment_date DATE, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_route (id INT PRIMARY KEY, assignment_id INT, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_route_stop (
           id INT PRIMARY KEY, route_id INT, shipment_id INT, status VARCHAR(20));
         CREATE TEMPORARY TABLE dev_v_shipment (id INT PRIMARY KEY, qr_code VARCHAR(64));
         INSERT INTO dev_driver VALUES (1, {DRIVER}), (2, 99);
         INSERT INTO dev_vehicle_assignment VALUES (1, 1, '{today}', 'confirmed'), (2, 2, '{today}', 'confirmed');
         INSERT INTO dev_route VALUES (1, 1, 'in_progress'), (2, 2, 'in_progress');
         INSERT INTO dev_route_stop VALUES
           (1, 1, 10, 'pending'), (2, 1, 11, 'pending'), (3, 2, 20, 'pending'), (4, 1, 12, 'reassigned');
         INSERT INTO dev_v_shipment VALUES (10, 'QR-10'), (11, 'QR-11'), (12, 'QR-12'), (20, 'QR-20');"
    ))
    .execute(&state.database)
    .await
    .unwrap();
    let token = state.jwt.issue(DRIVER, Purpose::Access).unwrap();
    let mut app = connect(&base, "/ws/driver", &token).await;

    // The socket has no acknowledgement: publish until the app is listening.
    let first = timeout(Duration::from_secs(5), async {
        loop {
            state.events.publish(None, cancel(10, true));
            if let Ok(Some(Ok(message))) = timeout(Duration::from_millis(200), app.next()).await {
                return message;
            }
        }
    })
    .await
    .expect("first alert");
    let first: DriverAlert = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(
        first,
        DriverAlert::ShipmentCancelled(CancelledShipment {
            shipment_id: 10,
            qr_code: Some("QR-10".to_owned()),
        })
    );

    // Not before delivery, not another driver's parcel, not a moved stop.
    state.events.publish(None, cancel(11, false));
    state.events.publish(None, cancel(20, true));
    state.events.publish(None, cancel(12, true));
    state.events.publish(None, cancel(11, true));
    let next = loop {
        match next_alert(&mut app).await {
            DriverAlert::ShipmentCancelled(CancelledShipment {
                shipment_id: 10, ..
            }) => continue,
            other => break other,
        }
    };
    assert_eq!(
        next,
        DriverAlert::ShipmentCancelled(CancelledShipment {
            shipment_id: 11,
            qr_code: Some("QR-11".to_owned()),
        })
    );
}
