use super::{Broker, Environment, relay_once};
use crate::{alerts, events::EventBus};
use domain::events::{DomainEvent, StoredEvent};
use sqlx::mysql::MySqlPoolOptions;
use std::{
    env,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

#[tokio::test]
#[ignore = "requires an empty amason_events_test database and a disposable JetStream server"]
async fn committed_outbox_survives_restart_and_a_repeated_delivery() {
    let db = MySqlPoolOptions::new()
        .connect(&env::var("EVENTS_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let database: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(database, "amason_events_test");
    sqlx::raw_sql(
        "CREATE TABLE dev_event (id BIGINT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(64), data JSON,
            actor VARCHAR(150), occurred_at DATETIME(3), source VARCHAR(40), published_at DATETIME(3));
         CREATE TABLE dev_app_user (id INT PRIMARY KEY, active TINYINT, type VARCHAR(20), department_id INT);
         INSERT INTO dev_app_user VALUES (1,1,'employee',2);
         CREATE TABLE dev_role (id INT PRIMARY KEY, department_id INT);
         INSERT INTO dev_role VALUES (1,2);
         CREATE TABLE dev_user_role (user_id INT, role_id INT);
         INSERT INTO dev_user_role VALUES (1,1);
         CREATE TABLE dev_role_permission (role_id INT, permission_id INT);
         INSERT INTO dev_role_permission VALUES (1,1);
         CREATE TABLE dev_permission (id INT PRIMARY KEY, code VARCHAR(80), department_id INT);
         INSERT INTO dev_permission VALUES (1,'tracking.view',NULL);
         CREATE TABLE dev_alert (id INT AUTO_INCREMENT PRIMARY KEY, type VARCHAR(50), entity VARCHAR(20),
            entity_id BIGINT, message VARCHAR(255), user_id INT, created_at DATETIME);",
    ).execute(&db).await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../../docs/database/0010_create_event_receipts.sql"
    ))
    .execute(&db)
    .await
    .unwrap();

    let bus = EventBus::new().with_outbox();
    let event = DomainEvent::ShipmentCancelled {
        shipment_id: 42,
        during_delivery: true,
    };
    let mut transaction = db.begin().await.unwrap();
    bus.stage(&mut *transaction, None, event.clone())
        .await
        .unwrap();
    transaction.rollback().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_event")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 0);

    let mut transaction = db.begin().await.unwrap();
    let envelope = bus.stage(&mut *transaction, None, event).await.unwrap();
    transaction.commit().await.unwrap();
    drop(bus);
    let id: i64 = sqlx::query_scalar("SELECT id FROM dev_event WHERE published_at IS NULL")
        .fetch_one(&db)
        .await
        .unwrap();
    let broker = Broker::connect(&env::var("EVENTS_TEST_NATS_URL").unwrap(), Environment::Dev)
        .await
        .unwrap();
    relay_once(&db, &broker).await.unwrap();
    relay_once(&db, &broker).await.unwrap();
    let marked: bool =
        sqlx::query_scalar("SELECT published_at IS NOT NULL FROM dev_event WHERE id=?")
            .bind(id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(marked);

    let (observed, mut deliveries) = tokio::sync::mpsc::unbounded_channel();
    let worker_db = db.clone();
    let worker = tokio::spawn(async move {
        let attempts = AtomicUsize::new(0);
        broker
            .consume("api-alerts", "shipment.cancelled", |event| {
                let db = worker_db.clone();
                let observed = observed.clone();
                let first = attempts.fetch_add(1, Ordering::Relaxed) == 0;
                async move {
                    if first {
                        return Err("Transient fixture failure".into());
                    }
                    alerts::handle_durable(&db, &Default::default(), event.clone()).await?;
                    let _ = observed.send(event);
                    Ok(())
                }
            })
            .await
    });
    let delivered = tokio::time::timeout(Duration::from_secs(8), deliveries.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(delivered.id, id as u64);
    assert_eq!(delivered.envelope.event, envelope.event);

    // Reproduce a repeated delivery after the alert transaction committed.
    alerts::handle_durable(
        &db,
        &Default::default(),
        StoredEvent {
            id: id as u64,
            envelope,
        },
    )
    .await
    .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dev_alert")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 1);
    worker.abort();
}
