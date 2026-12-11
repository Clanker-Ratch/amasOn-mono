//! State shared by every request handler.

use std::sync::Arc;

use domain::tracking::TrackingEvent;
use sqlx::MySqlPool;
use tokio::sync::broadcast;

use crate::auth::UserDirectory;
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
    /// Shared development token for the tracking sockets.
    // TODO(#14): replace with JWT validation when the login exists.
    pub tracking_token: Arc<str>,
    /// Employees the API accepts as callers.
    // TODO(#14): replace with the user table when the login exists.
    pub users: Arc<UserDirectory>,
    /// Internal mail, kept in memory until the provisional tables exist (BD-02).
    pub mail: Arc<MailService<InMemoryMessages>>,
}

impl AppState {
    pub fn new(tracking_token: impl Into<Arc<str>>, database: MySqlPool) -> Self {
        let (tracking, _) = broadcast::channel(TRACKING_CAPACITY);
        let users = Arc::new(UserDirectory::sample());
        Self {
            database,
            tracking,
            tracking_token: tracking_token.into(),
            mail: Arc::new(MailService::new(InMemoryMessages::default(), users.clone())),
            users,
        }
    }
}
