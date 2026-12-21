//! State shared by every request handler.

use std::path::PathBuf;
use std::sync::Arc;

use domain::tracking::TrackingEvent;
use files_service::Storage;
use sqlx::MySqlPool;
use tokio::sync::broadcast;

use crate::events::EventBus;
use crate::jwt::Jwt;
use crate::mail::{MailService, MailTransport, MariaDbMessages};
use crate::monitoring::MonitoringClient;
use crate::payments::RedsysConfig;
use crate::tracking::DeviationWatch;

/// Events kept for a panel that falls behind. At one position per van every
/// 5 seconds this is several ticks of a large fleet; older ones are dropped.
const TRACKING_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct AppState {
    /// Connection pool for backend database access.
    pub database: MySqlPool,
    /// Fan-out from the positions socket to every connected panel.
    pub tracking: broadcast::Sender<TrackingEvent>,
    /// Route deviation alarm of every vehicle (TRK-02).
    pub deviations: DeviationWatch,
    pub jwt: Jwt,
    /// Messages are stored in MariaDB; those to collaborators also go by SMTP.
    pub mail: Arc<MailService<MariaDbMessages>>,
    /// Domain events between modules (ADR 0005).
    pub events: EventBus,
    /// Private storage for uploaded documents.
    pub document_storage: Storage,
    pub(crate) auth_only: bool,
    pub(crate) redsys: Option<Arc<RedsysConfig>>,
    /// The internal `monitoring` service, when the environment runs it.
    pub(crate) monitoring: Option<MonitoringClient>,
}

impl AppState {
    pub fn new(jwt: Jwt, database: MySqlPool) -> Self {
        let (tracking, _) = broadcast::channel(TRACKING_CAPACITY);
        let events = EventBus::new();
        Self {
            mail: Arc::new(
                MailService::new(MariaDbMessages::new(database.clone()), database.clone())
                    .with_notifications(events.notifications().clone()),
            ),
            database,
            tracking,
            deviations: DeviationWatch::default(),
            jwt,
            events,
            document_storage: Storage::local_default(),
            auth_only: false,
            redsys: None,
            monitoring: None,
        }
    }

    /// Turns external mail on with the given transport (SMTP or a fake).
    pub fn with_mail_transport(mut self, transport: Arc<dyn MailTransport>) -> Self {
        self.mail = Arc::new(
            MailService::new(
                MariaDbMessages::new(self.database.clone()),
                self.database.clone(),
            )
            .with_transport(transport)
            .with_notifications(self.events.notifications().clone()),
        );
        self
    }

    pub fn with_document_root(mut self, root: PathBuf) -> Self {
        self.document_storage = Storage::local(root);
        self
    }

    pub fn with_configured_document_storage(mut self) -> Result<Self, &'static str> {
        self.document_storage = Storage::from_env()?;
        Ok(self)
    }

    pub fn with_monitoring(mut self, monitoring: Option<MonitoringClient>) -> Self {
        self.monitoring = monitoring;
        self
    }

    pub fn with_redsys(mut self, config: Option<RedsysConfig>) -> Self {
        self.redsys = config.map(Arc::new);
        self
    }
}
