//! In-process event bus (ADR 0005): modules publish domain events and any
//! module can subscribe to them, so they never call each other directly.

mod log;

use std::sync::Arc;

use chrono::Utc;
use domain::events::{DomainEvent, EventEnvelope};
use tokio::sync::broadcast;

pub use log::{EventLog, EventLogError, InMemoryEventLog, spawn_recorder};

/// Events kept for a subscriber that falls behind; older ones are dropped
/// for it and it is told how many it missed.
const CAPACITY: usize = 1024;

/// Fan-out of domain events to every subscriber. Cloning it is cheap and
/// every clone publishes to the same subscribers.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<Arc<EventEnvelope>>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        Self { sender }
    }

    /// Publishes an event that happens now. It never fails: with no
    /// subscribers the event is simply not delivered, which is no reason
    /// to fail the request that caused it.
    pub fn publish(&self, actor: Option<&str>, event: DomainEvent) -> Arc<EventEnvelope> {
        let envelope = Arc::new(EventEnvelope::new(
            event,
            actor.map(str::to_owned),
            Utc::now(),
        ));
        let _ = self.sender.send(Arc::clone(&envelope));
        envelope
    }

    /// Receives every event published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<EventEnvelope>> {
        self.sender.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
