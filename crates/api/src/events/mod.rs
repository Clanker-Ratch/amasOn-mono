//! In-process event bus (ADR 0005): modules publish domain events and any
//! module can subscribe to them, so they never call each other directly.

mod log;
mod outbox;

use std::sync::Arc;

use chrono::Utc;
use domain::{
    events::{DomainEvent, EventEnvelope},
    revocations::Revocations,
};
use tokio::sync::broadcast;

pub use log::{EventLog, EventLogError, InMemoryEventLog, spawn_recorder};
pub use outbox::{JetStreamConfig, ServiceMode, relay_once};

use crate::error::AppError;
use crate::notifications::Notifications;

/// Events kept for a subscriber that falls behind; older ones are dropped
/// for it and it is told how many it missed.
const CAPACITY: usize = 1024;

/// Fan-out of domain events to every subscriber. Cloning it is cheap and
/// every clone publishes to the same subscribers.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<Arc<EventEnvelope>>,
    outbox: bool,
    source: &'static str,
    split: bool,
    durable_registration: bool,
    revocations: Revocations,
    /// Live notifications of the web. They travel with the bus because the
    /// handlers that turn events into records (alerts, mail) also tell the
    /// affected users, on both the in-process and the JetStream paths.
    notifications: Notifications,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        Self {
            sender,
            outbox: false,
            source: "api",
            split: false,
            durable_registration: false,
            revocations: Revocations::default(),
            notifications: Notifications::new(),
        }
    }

    pub fn with_outbox(mut self) -> Self {
        self.outbox = true;
        self
    }

    /// Gets the event ready to publish after the caller commits.
    pub async fn stage(
        &self,
        executor: impl sqlx::MySqlExecutor<'_>,
        actor: Option<&str>,
        event: DomainEvent,
    ) -> Result<EventEnvelope, AppError> {
        let envelope = EventEnvelope::new(event, actor.map(str::to_owned), Utc::now());
        if self.outbox {
            outbox::insert(executor, &envelope, self.source).await?;
        }
        Ok(envelope)
    }

    pub(crate) async fn stage_store(
        executor: impl sqlx::MySqlExecutor<'_>,
        event: DomainEvent,
    ) -> Result<EventEnvelope, AppError> {
        let envelope = EventEnvelope::new(event, None, Utc::now());
        outbox::insert(executor, &envelope, "public-api").await?;
        Ok(envelope)
    }

    pub fn with_durable_registration(mut self) -> Self {
        self.outbox = true;
        self.durable_registration = true;
        self
    }

    pub fn for_service(mut self, mode: ServiceMode) -> Self {
        self.split = mode != ServiceMode::Monolith;
        if mode == ServiceMode::Authentication {
            self.source = "auth-service";
        }
        self
    }

    pub(crate) fn split(&self) -> bool {
        self.split
    }

    pub(crate) fn durable_registration(&self) -> bool {
        self.durable_registration
    }

    pub fn revocations(&self) -> &Revocations {
        &self.revocations
    }

    pub fn notifications(&self) -> &Notifications {
        &self.notifications
    }

    pub fn dispatch(&self, event: EventEnvelope) -> Arc<EventEnvelope> {
        self.revocations.apply(&event);
        let envelope = Arc::new(event);
        let _ = self.sender.send(Arc::clone(&envelope));
        envelope
    }

    /// Publishes an event that happens now. It never fails: with no
    /// subscribers the event is simply not delivered, which is no reason
    /// to fail the request that caused it.
    pub fn publish(&self, actor: Option<&str>, event: DomainEvent) -> Arc<EventEnvelope> {
        self.dispatch(EventEnvelope::new(
            event,
            actor.map(str::to_owned),
            Utc::now(),
        ))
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
