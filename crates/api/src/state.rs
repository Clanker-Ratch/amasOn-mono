//! State shared by every request handler.

use std::sync::Arc;

use domain::tracking::TrackingEvent;
use sqlx::MySqlPool;
use tokio::sync::broadcast;

use crate::events::EventBus;
use crate::jwt::Jwt;
use crate::mail::{InMemoryMessages, MailService};

/// Events kept for a panel that falls behind. At one position per van every
/// 5 seconds this is several ticks of a large fleet; older ones are dropped.
const TRACKING_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct AppState {
    /// Connection pool for backend database access.
    pub database: MySqlPool,
    /// Fan-out from the positions socket to every connected panel.
    pub tracking: broadcast::Sender<TrackingEvent>,
    pub jwt: Jwt,
    /// Internal messages are kept in memory.
    pub mail: Arc<MailService<InMemoryMessages>>,
    /// Domain events between modules (ADR 0005).
    pub events: EventBus,
}

impl AppState {
    pub fn new(jwt: Jwt, database: MySqlPool) -> Self {
        let (tracking, _) = broadcast::channel(TRACKING_CAPACITY);
        Self {
            mail: Arc::new(MailService::new(
                InMemoryMessages::default(),
                database.clone(),
            )),
            database,
            tracking,
            jwt,
            events: EventBus::new(),
        }
    }
}
