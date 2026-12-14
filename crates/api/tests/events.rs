//! Event bus and event recorder (EVT-01).

use std::sync::Arc;
use std::time::Duration;

use api::events::{EventBus, EventLog, InMemoryEventLog, spawn_recorder};
use domain::events::{DomainEvent, EventEnvelope};

fn status_changed(shipment_id: u64) -> DomainEvent {
    DomainEvent::ShipmentStatusChanged {
        shipment_id,
        from: "in_warehouse".into(),
        to: "out_for_delivery".into(),
    }
}

/// Waits until the recorder has written `count` events, so a test never
/// depends on how fast the spawned task runs.
async fn wait_for(log: &InMemoryEventLog, count: usize) -> Vec<EventEnvelope> {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let events = log.events();
            if events.len() >= count {
                return events;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the recorder did not write the events in time")
}

#[tokio::test]
async fn every_subscriber_receives_a_published_event() {
    let bus = EventBus::new();
    let mut panel = bus.subscribe();
    let mut rescue = bus.subscribe();

    let published = bus.publish(Some("logistics@amason.com"), status_changed(42));

    assert_eq!(panel.recv().await.unwrap(), published);
    assert_eq!(rescue.recv().await.unwrap(), published);
    assert_eq!(published.actor.as_deref(), Some("logistics@amason.com"));
}

#[tokio::test]
async fn publishing_without_subscribers_does_not_fail() {
    let bus = EventBus::new();

    let published = bus.publish(None, status_changed(42));

    assert_eq!(published.event, status_changed(42));
}

#[tokio::test]
async fn clones_of_the_bus_publish_to_the_same_subscribers() {
    let bus = EventBus::new();
    let mut listener = bus.subscribe();

    bus.clone().publish(None, status_changed(7));

    assert_eq!(listener.recv().await.unwrap().event, status_changed(7));
}

#[tokio::test]
async fn the_recorder_keeps_every_event_in_publish_order() {
    let bus = EventBus::new();
    let log = Arc::new(InMemoryEventLog::default());
    spawn_recorder(&bus, Arc::clone(&log));

    bus.publish(Some("logistics@amason.com"), status_changed(1));
    bus.publish(None, status_changed(2));
    bus.publish(
        Some("driver3@amason.com"),
        DomainEvent::DeliveryCompleted { shipment_id: 1 },
    );

    let events = wait_for(&log, 3).await;
    assert_eq!(events[0].event, status_changed(1));
    assert_eq!(events[1].event, status_changed(2));
    assert_eq!(events[1].actor, None);
    assert_eq!(
        events[2].event,
        DomainEvent::DeliveryCompleted { shipment_id: 1 }
    );
    assert_eq!(events[2].actor.as_deref(), Some("driver3@amason.com"));
}

#[tokio::test]
async fn the_recorder_stops_when_the_bus_is_dropped() {
    let bus = EventBus::new();
    let recorder = spawn_recorder(&bus, Arc::new(InMemoryEventLog::default()));

    drop(bus);

    tokio::time::timeout(Duration::from_secs(2), recorder)
        .await
        .expect("the recorder kept running after the bus was dropped")
        .unwrap();
}

#[tokio::test]
async fn the_in_memory_log_drops_the_oldest_events_past_its_limit() {
    let log = InMemoryEventLog::with_limit(2);
    let bus = EventBus::new();

    for shipment_id in 1..=3 {
        log.append(&bus.publish(None, status_changed(shipment_id)))
            .await
            .unwrap();
    }

    let kept: Vec<_> = log
        .events()
        .into_iter()
        .map(|envelope| envelope.event)
        .collect();
    assert_eq!(kept, vec![status_changed(2), status_changed(3)]);
}
