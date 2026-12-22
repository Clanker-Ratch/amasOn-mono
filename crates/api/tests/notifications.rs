//! `/ws/notifications` on a real server, as the management web uses it:
//! alerts written from domain events reach only their recipients, live.

use std::env;
use std::time::Duration;

use api::alerts::spawn_alert_writer;
use api::jwt::{AccountKind, Jwt, Purpose};
use api::{AppState, app};
use domain::events::DomainEvent;
use domain::tracking::AuthMessage;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sqlx::mysql::MySqlPoolOptions;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Holds `tracking.view`, so a route deviation alerts them.
const VIEWER: i32 = 1;
/// Active, with no role: no alert of the live map is theirs.
const NO_PERMISSION: i32 = 2;
const INACTIVE: i32 = 3;
const COLLABORATOR: i32 = 4;

async fn serve(database: sqlx::MySqlPool) -> (String, AppState) {
    let state = AppState::new(Jwt::new(&[6; 32]).unwrap(), database);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(axum::serve(listener, app(state.clone())).into_future());
    (base, state)
}

async fn connect(base: &str, token: &str) -> Socket {
    let (mut socket, _) = connect_async(format!("{base}/ws/notifications"))
        .await
        .unwrap();
    let auth = serde_json::to_string(&AuthMessage {
        token: token.to_owned(),
    })
    .unwrap();
    socket.send(Message::text(auth)).await.unwrap();
    socket
}

async fn next_message(socket: &mut Socket) -> Message {
    timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("message before timeout")
        .expect("socket open")
        .expect("valid frame")
}

async fn assert_rejected(socket: &mut Socket, who: &str) {
    match next_message(socket).await {
        Message::Close(Some(frame)) => assert_eq!(frame.code, CloseCode::Policy, "{who}"),
        other => panic!("expected a close frame for {who}, got {other:?}"),
    }
}

/// The socket has no acknowledgement after the token, so wait until the
/// server has subscribed it.
async fn wait_for_listeners(state: &AppState, count: usize) {
    timeout(Duration::from_secs(5), async {
        while state.events.notifications().listeners() < count {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("sockets subscribed");
}

#[tokio::test]
async fn a_wrong_token_or_another_account_is_closed() {
    // No database: the token checks come first, and a valid employee token
    // that cannot be checked is refused too.
    let database = MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_secs(1))
        .connect_lazy("mysql://test:test@127.0.0.1:1/test")
        .unwrap();
    let (base, state) = serve(database).await;
    let tokens = [
        ("wrong", "wrong".to_owned()),
        (
            "customer",
            state
                .jwt
                .issue_for(5, Purpose::Access, AccountKind::Customer)
                .unwrap(),
        ),
        ("simulator", state.jwt.issue(5, Purpose::Simulator).unwrap()),
        (
            "unchecked employee",
            state.jwt.issue(VIEWER, Purpose::Access).unwrap(),
        ),
    ];
    for (who, token) in tokens {
        let mut socket = connect(&base, &token).await;
        assert_rejected(&mut socket, who).await;
    }
    assert_eq!(state.events.notifications().listeners(), 0);
}

#[tokio::test]
#[ignore = "requires the disposable MariaDB database in AUTH_TEST_DATABASE_URL"]
async fn each_employee_is_told_only_of_their_own_alerts() {
    let url = env::var("AUTH_TEST_DATABASE_URL").expect("set the disposable test database URL");
    // One connection that holds temporary tables, so this test can share the
    // CI database with others and leave nothing behind.
    let database = MySqlPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE dev_app_user (id INT PRIMARY KEY, type VARCHAR(20) NOT NULL,
           active TINYINT(1) NOT NULL, department_id INT);
         INSERT INTO dev_app_user VALUES (1,'employee',1,10),(2,'employee',1,10),(3,'employee',0,10),
           (4,'collaborator',1,NULL);
         CREATE TEMPORARY TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,10);
         CREATE TEMPORARY TABLE dev_user_role (user_id INT, role_id INT, PRIMARY KEY (user_id, role_id));
         INSERT INTO dev_user_role VALUES (1,1),(3,1);
         CREATE TEMPORARY TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'tracking.view',NULL);
         CREATE TEMPORARY TABLE dev_role_permission (role_id INT, permission_id INT, PRIMARY KEY (role_id, permission_id));
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TEMPORARY TABLE dev_alert (id BIGINT PRIMARY KEY AUTO_INCREMENT,
           type ENUM('route_deviation','delivery_cancellation','logistics_application') NOT NULL,
           entity VARCHAR(50) NOT NULL, entity_id BIGINT NOT NULL, message VARCHAR(255) NOT NULL,
           department_id INT, user_id INT, is_read TINYINT(1) NOT NULL DEFAULT 0,
           created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);",
    )
    .execute(&database)
    .await
    .unwrap();
    let (base, state) = serve(database.clone()).await;
    spawn_alert_writer(&state.events, database.clone());

    for (who, token) in [
        (
            "inactive",
            state.jwt.issue(INACTIVE, Purpose::Access).unwrap(),
        ),
        (
            "collaborator",
            state
                .jwt
                .issue_for(COLLABORATOR, Purpose::Access, AccountKind::Collaborator)
                .unwrap(),
        ),
    ] {
        let mut socket = connect(&base, &token).await;
        assert_rejected(&mut socket, who).await;
    }

    let mut viewer = connect(&base, &state.jwt.issue(VIEWER, Purpose::Access).unwrap()).await;
    let mut other = connect(
        &base,
        &state.jwt.issue(NO_PERMISSION, Purpose::Access).unwrap(),
    )
    .await;
    wait_for_listeners(&state, 2).await;

    state.events.publish(
        None,
        DomainEvent::VehicleDeviated {
            vehicle: "van-3".into(),
            route_id: 7,
            distance_m: 2500,
        },
    );

    let message = next_message(&mut viewer).await;
    let pushed: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
    // The push names the viewer's own alert row, already committed.
    let alert_id: i64 =
        sqlx::query_scalar("SELECT id FROM dev_alert WHERE user_id = ? AND entity_id = 7")
            .bind(VIEWER)
            .fetch_one(&database)
            .await
            .unwrap();
    assert_eq!(pushed, json!({"type": "alert.created", "id": alert_id}));
    assert!(
        timeout(Duration::from_millis(300), other.next())
            .await
            .is_err(),
        "an employee without the permission is not told"
    );
}
