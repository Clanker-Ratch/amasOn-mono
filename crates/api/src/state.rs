//! State shared by every request handler.

use std::path::PathBuf;
use std::sync::Arc;

use domain::tracking::TrackingEvent;
use sqlx::MySqlPool;
use tokio::sync::broadcast;

use crate::auth::UserDirectory;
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
    /// Employees the API accepts as callers.
    // TODO(#14): replace with the user table when the login exists.
    pub users: Arc<UserDirectory>,
    /// Internal mail, kept in memory until the provisional tables exist (BD-02).
    pub mail: Arc<MailService<InMemoryMessages>>,
    /// Domain events between modules (ADR 0005).
    pub events: EventBus,
    /// Private storage for uploaded documents.
    pub(crate) document_root: PathBuf,
}

impl AppState {
    pub fn new(jwt: Jwt, database: MySqlPool) -> Self {
        let (tracking, _) = broadcast::channel(TRACKING_CAPACITY);
        let users = Arc::new(UserDirectory::sample());
        Self {
            database,
            tracking,
            jwt,
            mail: Arc::new(MailService::new(InMemoryMessages::default(), users.clone())),
            users,
            events: EventBus::new(),
            document_root: std::env::var_os("DOCUMENT_STORAGE_DIR")
                .map_or_else(|| PathBuf::from("var/documents"), PathBuf::from),
        }
    }

    pub fn with_document_root(mut self, root: PathBuf) -> Self {
        self.document_root = root;
        self
    }
}
