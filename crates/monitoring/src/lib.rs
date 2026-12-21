//! Monitoring service (ADR 0009, step 5): a light process that watches the
//! other services and the events between them.
//!
//! - It asks each service's `GET /health` at a fixed interval and keeps
//!   whether it is up, since when and how long it took to answer.
//! - It listens to every business event of its environment on NATS
//!   (`amason.<env>.>`) and counts them by type, including the dead-letter
//!   subjects (`dlq.<consumer>.<type>`) where failing messages end up.
//! - It serves the result as JSON on `GET /status`, on the internal network
//!   only. The management API shows it to the administrator.
//!
//! It keeps everything in memory: a restart starts the counters again, which
//! is fine for a view of what is happening now. The event log in the
//! database stays the record of what happened.

pub mod config;
mod server;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use domain::time::to_madrid_string;
use serde::Serialize;

pub use server::router;

/// What a health check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Up { latency: Duration },
    Down { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// Not checked yet since monitoring started.
    Unknown,
    Up,
    Down,
}

#[derive(Debug, Clone)]
struct ServiceState {
    name: String,
    health: Health,
    /// When the service entered its current health.
    since: Option<DateTime<Utc>>,
    checked_at: Option<DateTime<Utc>>,
    latency_ms: Option<u64>,
    /// Checks failed in a row; 0 while it is up.
    failures: u32,
    reason: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Counter {
    count: u64,
    last_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default)]
struct State {
    started_at: Option<DateTime<Utc>>,
    services: Vec<ServiceState>,
    broker_configured: bool,
    broker_connected: bool,
    events: BTreeMap<String, Counter>,
    dead_letters: BTreeMap<String, Counter>,
    ignored: u64,
}

/// The shared view of the environment. Cloning it is cheap and every clone
/// sees the same state.
#[derive(Clone)]
pub struct Monitor {
    environment: &'static str,
    state: Arc<Mutex<State>>,
}

impl Monitor {
    /// `services` are the names of the services checked, in display order.
    pub fn new(
        environment: &'static str,
        services: &[String],
        broker_configured: bool,
        now: DateTime<Utc>,
    ) -> Self {
        let services = services
            .iter()
            .map(|name| ServiceState {
                name: name.clone(),
                health: Health::Unknown,
                since: None,
                checked_at: None,
                latency_ms: None,
                failures: 0,
                reason: None,
            })
            .collect();
        Self {
            environment,
            state: Arc::new(Mutex::new(State {
                started_at: Some(now),
                services,
                broker_configured,
                ..State::default()
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves counters, not invariants: keep going.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Records a health check. A change of health is written to the log,
    /// which is where the alert of a service going down shows first.
    pub fn record_check(&self, service: &str, check: Check, now: DateTime<Utc>) {
        let mut state = self.lock();
        let Some(entry) = state.services.iter_mut().find(|each| each.name == service) else {
            return;
        };
        let health = match &check {
            Check::Up { .. } => Health::Up,
            Check::Down { .. } => Health::Down,
        };
        if entry.health != health {
            match &check {
                Check::Up { .. } => eprintln!("monitoring: {service} is up"),
                Check::Down { reason } => eprintln!("monitoring: {service} is down: {reason}"),
            }
            entry.health = health;
            entry.since = Some(now);
        }
        entry.checked_at = Some(now);
        match check {
            Check::Up { latency } => {
                entry.latency_ms = Some(u64::try_from(latency.as_millis()).unwrap_or(u64::MAX));
                entry.failures = 0;
                entry.reason = None;
            }
            Check::Down { reason } => {
                entry.latency_ms = None;
                entry.failures = entry.failures.saturating_add(1);
                entry.reason = Some(reason);
            }
        }
    }

    pub fn record_broker(&self, connected: bool) {
        let mut state = self.lock();
        if state.broker_connected != connected {
            eprintln!(
                "monitoring: NATS {}",
                if connected {
                    "connected"
                } else {
                    "disconnected"
                }
            );
        }
        state.broker_connected = connected;
    }

    /// Counts one message seen on NATS. Subjects of another environment or
    /// outside the event naming are counted apart and otherwise ignored.
    pub fn record_event(&self, subject: &str, now: DateTime<Utc>) {
        let mut state = self.lock();
        let prefix = format!("amason.{}.", self.environment);
        let Some(kind) = subject
            .strip_prefix(&prefix)
            .filter(|kind| !kind.is_empty())
        else {
            state.ignored += 1;
            return;
        };
        let counters = if let Some(dead) = kind.strip_prefix("dlq.") {
            eprintln!("monitoring: dead letter on {dead}");
            &mut state.dead_letters
        } else {
            &mut state.events
        };
        let key = kind.strip_prefix("dlq.").unwrap_or(kind).to_owned();
        let counter = counters.entry(key).or_default();
        counter.count += 1;
        counter.last_at = Some(now);
    }

    /// The JSON served on `GET /status`.
    pub fn snapshot(&self) -> Snapshot {
        let state = self.lock();
        let madrid = |at: &Option<DateTime<Utc>>| at.as_ref().map(to_madrid_string);
        let counters = |map: &BTreeMap<String, Counter>| {
            map.iter()
                .map(|(name, counter)| EventCount {
                    name: name.clone(),
                    count: counter.count,
                    last_at: madrid(&counter.last_at),
                })
                .collect::<Vec<_>>()
        };

        let mut problems = Vec::new();
        for service in &state.services {
            if service.health == Health::Down {
                problems.push(format!("{} is down", service.name));
            }
        }
        if state.broker_configured && !state.broker_connected {
            problems.push("NATS is not reachable".to_owned());
        }
        for (name, counter) in &state.dead_letters {
            problems.push(format!(
                "{} dead-letter message(s) on {name}",
                counter.count
            ));
        }

        Snapshot {
            environment: self.environment,
            started_at: madrid(&state.started_at),
            problems,
            services: state
                .services
                .iter()
                .map(|service| ServiceStatus {
                    name: service.name.clone(),
                    health: service.health,
                    since: madrid(&service.since),
                    checked_at: madrid(&service.checked_at),
                    latency_ms: service.latency_ms,
                    failures: service.failures,
                    reason: service.reason.clone(),
                })
                .collect(),
            broker: BrokerStatus {
                configured: state.broker_configured,
                connected: state.broker_connected,
            },
            events: EventTotals {
                total: state.events.values().map(|counter| counter.count).sum(),
                by_type: counters(&state.events),
                dead_letters: counters(&state.dead_letters),
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub environment: &'static str,
    pub started_at: Option<String>,
    /// What needs attention now, in plain words. Empty when all is well.
    pub problems: Vec<String>,
    pub services: Vec<ServiceStatus>,
    pub broker: BrokerStatus,
    pub events: EventTotals,
}

#[derive(Debug, Serialize)]
pub struct ServiceStatus {
    pub name: String,
    pub health: Health,
    pub since: Option<String>,
    pub checked_at: Option<String>,
    pub latency_ms: Option<u64>,
    pub failures: u32,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BrokerStatus {
    pub configured: bool,
    pub connected: bool,
}

#[derive(Debug, Serialize)]
pub struct EventTotals {
    /// Business events seen since monitoring started (dead letters apart).
    pub total: u64,
    pub by_type: Vec<EventCount>,
    /// Keyed by `<consumer>.<type>`, as in the dead-letter subject.
    pub dead_letters: Vec<EventCount>,
}

#[derive(Debug, Serialize)]
pub struct EventCount {
    pub name: String,
    pub count: u64,
    pub last_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn at(minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 21, 9, minute, 0).unwrap()
    }

    fn monitor() -> Monitor {
        Monitor::new(
            "dev",
            &["api".to_owned(), "auth-service".to_owned()],
            true,
            at(0),
        )
    }

    #[test]
    fn services_start_unknown_until_checked() {
        let snapshot = monitor().snapshot();
        assert_eq!(snapshot.services[0].health, Health::Unknown);
        assert_eq!(
            snapshot.started_at.as_deref(),
            Some("2026-12-21T10:00:00+01:00")
        );
        assert!(
            snapshot
                .problems
                .contains(&"NATS is not reachable".to_owned())
        );
    }

    #[test]
    fn a_service_keeps_since_when_it_is_down() {
        let monitor = monitor();
        monitor.record_broker(true);
        monitor.record_check(
            "api",
            Check::Up {
                latency: Duration::from_millis(12),
            },
            at(1),
        );
        monitor.record_check(
            "api",
            Check::Down {
                reason: "timeout".into(),
            },
            at(2),
        );
        monitor.record_check(
            "api",
            Check::Down {
                reason: "refused".into(),
            },
            at(3),
        );

        let snapshot = monitor.snapshot();
        let api = &snapshot.services[0];
        assert_eq!(api.health, Health::Down);
        assert_eq!(api.since.as_deref(), Some("2026-12-21T10:02:00+01:00"));
        assert_eq!(api.checked_at.as_deref(), Some("2026-12-21T10:03:00+01:00"));
        assert_eq!(api.failures, 2);
        assert_eq!(api.reason.as_deref(), Some("refused"));
        assert_eq!(api.latency_ms, None);
        assert_eq!(snapshot.problems, vec!["api is down".to_owned()]);
    }

    #[test]
    fn recovering_clears_the_failures() {
        let monitor = monitor();
        monitor.record_check(
            "api",
            Check::Down {
                reason: "timeout".into(),
            },
            at(1),
        );
        monitor.record_check(
            "api",
            Check::Up {
                latency: Duration::from_millis(8),
            },
            at(2),
        );
        let api = &monitor.snapshot().services[0];
        assert_eq!(
            (api.health, api.failures, api.latency_ms),
            (Health::Up, 0, Some(8))
        );
        assert_eq!(api.reason, None);
    }

    #[test]
    fn unknown_services_are_ignored() {
        let monitor = monitor();
        monitor.record_check("other", Check::Down { reason: "x".into() }, at(1));
        assert!(
            monitor
                .snapshot()
                .services
                .iter()
                .all(|s| s.name != "other")
        );
    }

    #[test]
    fn events_are_counted_by_type_and_dead_letters_apart() {
        let monitor = monitor();
        monitor.record_broker(true);
        monitor.record_event("amason.dev.shipment.cancelled", at(1));
        monitor.record_event("amason.dev.shipment.cancelled", at(2));
        monitor.record_event("amason.dev.user.logged_in", at(3));
        monitor.record_event("amason.dev.dlq.api-alerts.shipment.cancelled", at(4));
        // Another environment's subjects and malformed ones are not counted.
        monitor.record_event("amason.prod.user.logged_in", at(5));
        monitor.record_event("amason.dev.", at(5));

        let snapshot = monitor.snapshot();
        assert_eq!(
            serde_json::to_value(&snapshot.events).unwrap(),
            json!({
                "total": 3,
                "by_type": [
                    {"name": "shipment.cancelled", "count": 2, "last_at": "2026-12-21T10:02:00+01:00"},
                    {"name": "user.logged_in", "count": 1, "last_at": "2026-12-21T10:03:00+01:00"}
                ],
                "dead_letters": [
                    {"name": "api-alerts.shipment.cancelled", "count": 1, "last_at": "2026-12-21T10:04:00+01:00"}
                ]
            })
        );
        assert_eq!(
            snapshot.problems,
            vec!["1 dead-letter message(s) on api-alerts.shipment.cancelled".to_owned()]
        );
    }

    #[test]
    fn without_a_broker_its_absence_is_no_problem() {
        let monitor = Monitor::new("prod", &[], false, at(0));
        assert!(monitor.snapshot().problems.is_empty());
    }
}
