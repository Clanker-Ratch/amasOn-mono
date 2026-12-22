//! Settings of the monitoring service, read from the environment.

use std::time::Duration;

/// Where it listens when `MONITORING_BIND_ADDR` is not set.
const DEFAULT_BIND_ADDR: &str = "127.0.0.1:9100";
/// How often each service is checked when `MONITORING_INTERVAL_SECONDS` is not set.
const DEFAULT_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    /// The full URL of the service's health check, such as `http://api:3000/health`.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub bind_addr: String,
    pub environment: &'static str,
    /// `None` when there is no broker to listen to.
    pub nats_url: Option<String>,
    pub targets: Vec<Target>,
    pub interval: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the settings through `lookup`, so tests need no process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let environment = match lookup("NATS_ENV").as_deref() {
            Some("dev") => "dev",
            Some("prod") => "prod",
            _ => return Err("NATS_ENV must be dev or prod".into()),
        };
        let nats_url = lookup("NATS_URL").filter(|url| !url.trim().is_empty());
        let targets = parse_targets(&lookup("MONITORING_TARGETS").unwrap_or_default())?;
        let interval = match lookup("MONITORING_INTERVAL_SECONDS") {
            None => DEFAULT_INTERVAL,
            Some(value) => match value.parse::<u64>() {
                Ok(seconds @ 5..=3600) => Duration::from_secs(seconds),
                _ => return Err("MONITORING_INTERVAL_SECONDS must be between 5 and 3600".into()),
            },
        };
        Ok(Self {
            bind_addr: lookup("MONITORING_BIND_ADDR").unwrap_or_else(|| DEFAULT_BIND_ADDR.into()),
            environment,
            nats_url,
            targets,
            interval,
        })
    }
}

/// `MONITORING_TARGETS` is `name=url` pairs separated by commas, such as
/// `api=http://api:3000/health,auth-service=http://auth-service:3000/health`.
/// Only plain HTTP is accepted: the services are on the internal network.
fn parse_targets(value: &str) -> Result<Vec<Target>, String> {
    let mut targets: Vec<Target> = Vec::new();
    for pair in value
        .split(',')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
    {
        let Some((name, url)) = pair.split_once('=') else {
            return Err(format!("MONITORING_TARGETS: expected name=url, got {pair}"));
        };
        let (name, url) = (name.trim(), url.trim());
        let valid_name = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !valid_name {
            return Err(format!("MONITORING_TARGETS: invalid service name {name}"));
        }
        if !url.starts_with("http://") || url.len() <= "http://".len() {
            return Err(format!("MONITORING_TARGETS: {name} needs an http:// URL"));
        }
        if targets.iter().any(|target| target.name == name) {
            return Err(format!("MONITORING_TARGETS: {name} is listed twice"));
        }
        targets.push(Target {
            name: name.to_owned(),
            url: url.to_owned(),
        });
    }
    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> Result<Config, String> {
        let values: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Config::from_lookup(|name| values.get(name).cloned())
    }

    #[test]
    fn reads_every_setting() {
        let config = config(&[
            ("NATS_ENV", "dev"),
            ("NATS_URL", "nats://nats:4222"),
            ("MONITORING_BIND_ADDR", "0.0.0.0:9100"),
            ("MONITORING_INTERVAL_SECONDS", "15"),
            (
                "MONITORING_TARGETS",
                "api=http://api:3000/health, auth-service=http://auth-service:3000/health",
            ),
        ])
        .unwrap();
        assert_eq!(config.environment, "dev");
        assert_eq!(config.nats_url.as_deref(), Some("nats://nats:4222"));
        assert_eq!(config.bind_addr, "0.0.0.0:9100");
        assert_eq!(config.interval, Duration::from_secs(15));
        assert_eq!(
            config.targets,
            vec![
                Target {
                    name: "api".into(),
                    url: "http://api:3000/health".into()
                },
                Target {
                    name: "auth-service".into(),
                    url: "http://auth-service:3000/health".into()
                },
            ]
        );
    }

    #[test]
    fn defaults_leave_out_what_is_optional() {
        let config = config(&[("NATS_ENV", "prod"), ("NATS_URL", " ")]).unwrap();
        assert_eq!(config.nats_url, None);
        assert!(config.targets.is_empty());
        assert_eq!(config.interval, DEFAULT_INTERVAL);
        assert_eq!(config.bind_addr, DEFAULT_BIND_ADDR);
    }

    #[test]
    fn rejects_wrong_settings() {
        assert!(config(&[]).is_err());
        assert!(config(&[("NATS_ENV", "staging")]).is_err());
        for targets in [
            "api",
            "API=http://api:3000/health",
            "api=https://api/health",
            "api=http://",
            "api=http://a/health,api=http://b/health",
        ] {
            assert!(
                config(&[("NATS_ENV", "dev"), ("MONITORING_TARGETS", targets)]).is_err(),
                "{targets} should be rejected"
            );
        }
        for interval in ["1", "abc", "99999"] {
            assert!(
                config(&[
                    ("NATS_ENV", "dev"),
                    ("MONITORING_INTERVAL_SECONDS", interval)
                ])
                .is_err()
            );
        }
    }
}
