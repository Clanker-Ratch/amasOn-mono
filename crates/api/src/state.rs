//! State shared by every request handler.

use std::sync::Arc;

use domain::tracking::TrackingEvent;
use tokio::sync::broadcast;

/// Events kept for a panel that falls behind. At one position per van every
/// 5 seconds this is several ticks of a large fleet; older ones are dropped.
const TRACKING_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct AppState {
    /// Fan-out from the positions socket to every connected panel.
    pub tracking: broadcast::Sender<TrackingEvent>,
    /// Shared development token for the tracking sockets.
    // TODO(#14): replace with JWT validation when the login exists.
    pub tracking_token: Arc<str>,
}

impl AppState {
    pub fn new(tracking_token: impl Into<Arc<str>>) -> Self {
        let (tracking, _) = broadcast::channel(TRACKING_CAPACITY);
        Self {
            tracking,
            tracking_token: tracking_token.into(),
        }
    }
}
