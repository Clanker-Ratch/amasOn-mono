//! `GET /api/v1/monitoring`: the administrator's view of the `monitoring`
//! service (ADR 0009, "internal dashboard behind the management web").
//! That service has no public port, so the API reads its status on the
//! internal network and hands it over unchanged.

use std::time::Duration;

use axum::{Json, Router, extract::State, routing::get};
use serde_json::Value;

use crate::{AppState, auth::EmployeeAccess, error::AppError, tables::sql};

/// The monitoring service answers from memory: a slow answer means trouble.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Where the API reads the status of the environment.
#[derive(Clone)]
pub struct MonitoringClient {
    client: reqwest::Client,
    status_url: String,
}

impl MonitoringClient {
    /// `base_url` is the service's internal address, such as
    /// `http://monitoring:9100` (`MONITORING_URL`).
    pub fn new(base_url: &str) -> Result<Self, &'static str> {
        let base_url = base_url.trim().trim_end_matches('/');
        if !base_url.starts_with("http://") || base_url.len() <= "http://".len() {
            return Err("MONITORING_URL must be an http:// URL on the internal network");
        }
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|_| "Could not build the monitoring HTTP client")?;
        Ok(Self {
            client,
            status_url: format!("{base_url}/status"),
        })
    }

    async fn status(&self) -> Result<Value, String> {
        let response = self
            .client
            .get(&self.status_url)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        let body = response.bytes().await.map_err(|error| error.to_string())?;
        serde_json::from_slice(&body).map_err(|_| "not JSON".to_owned())
    }
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/monitoring", get(status))
}

fn unavailable() -> AppError {
    AppError::Unavailable {
        code: "MONITORING_UNAVAILABLE",
        message: "the monitoring service is not available",
    }
}

/// Only an active administrator: the status names every service and event
/// of the environment.
async fn status(
    State(state): State<AppState>,
    caller: EmployeeAccess,
) -> Result<Json<Value>, AppError> {
    let admin: bool = sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE id = ? AND active = 1 AND type = 'admin')",
    ))
    .bind(caller.user_id)
    .fetch_one(&state.database)
    .await
    .map_err(|_| AppError::Internal("Administrator lookup failed".into()))?;
    if !admin {
        return Err(AppError::Forbidden);
    }
    let Some(monitoring) = &state.monitoring else {
        return Err(unavailable());
    };
    monitoring.status().await.map(Json).map_err(|error| {
        eprintln!("monitoring status failed: {error}");
        unavailable()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_internal_http_urls_are_accepted() {
        assert_eq!(
            MonitoringClient::new("http://monitoring:9100/")
                .unwrap()
                .status_url,
            "http://monitoring:9100/status"
        );
        for wrong in ["", "http://", "https://monitoring:9100", "monitoring:9100"] {
            assert!(MonitoringClient::new(wrong).is_err(), "{wrong}");
        }
    }
}
