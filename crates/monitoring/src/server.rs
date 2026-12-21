//! The internal HTTP endpoints of the monitoring service.

use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};

use crate::{Monitor, Snapshot};

/// `GET /status` with the whole view and `GET /health` for the container.
/// Neither is published outside the Compose network.
pub fn router(monitor: Monitor) -> Router {
    Router::new()
        .route("/status", get(status))
        .route("/health", get(health))
        .with_state(monitor)
}

async fn status(State(monitor): State<Monitor>) -> Json<Snapshot> {
    Json(monitor.snapshot())
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use chrono::Utc;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn status_serves_the_snapshot() {
        let monitor = Monitor::new("dev", &["api".to_owned()], false, Utc::now());
        monitor.record_event("amason.dev.user.logged_in", Utc::now());
        let response = router(monitor)
            .oneshot(Request::get("/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["environment"], "dev");
        assert_eq!(value["services"][0]["name"], "api");
        assert_eq!(value["services"][0]["health"], "unknown");
        assert_eq!(value["events"]["total"], 1);
    }
}
