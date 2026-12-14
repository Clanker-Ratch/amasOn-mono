//! The event log: every published event, in order. It is the business
//! history behind the audit trail and the daily summary.

use std::collections::VecDeque;
use std::error::Error;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use domain::events::EventEnvelope;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;

use super::EventBus;

pub type EventLogError = Box<dyn Error + Send + Sync>;

/// Where the recorder keeps the events. The in-memory version below is used
/// until the `dev_event` table exists (EVT-02); a MariaDB version replaces
/// it without changing the bus or the publishers.
pub trait EventLog: Send + Sync + 'static {
    fn append(
        &self,
        event: &EventEnvelope,
    ) -> impl Future<Output = Result<(), EventLogError>> + Send;
}

/// Events kept in memory before the oldest are dropped. The log lives as long
/// as the API, so without a limit it would grow without end.
const IN_MEMORY_LIMIT: usize = 10_000;

/// Keeps the latest events in memory: they are lost when the API stops.
#[derive(Debug)]
pub struct InMemoryEventLog {
    limit: usize,
    events: Mutex<VecDeque<EventEnvelope>>,
}

impl InMemoryEventLog {
    pub fn with_limit(limit: usize) -> Self {
        Self {
            limit,
            events: Mutex::new(VecDeque::new()),
        }
    }

    /// The events kept, oldest first.
    pub fn events(&self) -> Vec<EventEnvelope> {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        events.iter().cloned().collect()
    }
}

impl Default for InMemoryEventLog {
    fn default() -> Self {
        Self::with_limit(IN_MEMORY_LIMIT)
    }
}

impl EventLog for InMemoryEventLog {
    async fn append(&self, event: &EventEnvelope) -> Result<(), EventLogError> {
        let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        if events.len() == self.limit {
            events.pop_front();
        }
        events.push_back(event.clone());
        Ok(())
    }
}

/// Appends every event published on `bus` to `log`, in order, until the bus
/// is dropped. It subscribes before returning, so no event published after
/// the call is missed. A failed append is reported and the recorder carries
/// on: one bad write must not stop the history.
pub fn spawn_recorder<L: EventLog>(bus: &EventBus, log: Arc<L>) -> JoinHandle<()> {
    let mut events = bus.subscribe();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Err(error) = log.append(&event).await {
                        eprintln!("could not record an event: {error}");
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    eprintln!("the event recorder fell behind and missed {missed} events");
                }
                Err(RecvError::Closed) => break,
            }
        }
    })
}
