//! Monitoring service (ADR 0009, step 5). See the library for what it does.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use chrono::Utc;
use futures_util::StreamExt;
use monitoring::{Check, Monitor, config::Config, config::Target, router};
use tokio::net::TcpListener;

/// A health check slower than this counts as down.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Wait before connecting to NATS again after losing it.
const RECONNECT: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let names: Vec<String> = config
        .targets
        .iter()
        .map(|target| target.name.clone())
        .collect();
    let monitor = Monitor::new(
        config.environment,
        &names,
        config.nats_url.is_some(),
        Utc::now(),
    );

    let listener = match TcpListener::bind(&config.bind_addr).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("could not listen on {}: {error}", config.bind_addr);
            return ExitCode::FAILURE;
        }
    };
    println!("monitoring listening on {}", config.bind_addr);

    let client = match reqwest::Client::builder().timeout(CHECK_TIMEOUT).build() {
        Ok(client) => client,
        Err(error) => {
            eprintln!("could not build the HTTP client: {error}");
            return ExitCode::FAILURE;
        }
    };
    for target in config.targets.clone() {
        tokio::spawn(check_forever(
            monitor.clone(),
            client.clone(),
            target,
            config.interval,
        ));
    }
    match config.nats_url.clone() {
        Some(url) => {
            tokio::spawn(listen_forever(monitor.clone(), url, config.environment));
        }
        None => println!("NATS_URL is not set: events are not watched"),
    }

    match axum::serve(listener, router(monitor)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("monitoring stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn check_forever(
    monitor: Monitor,
    client: reqwest::Client,
    target: Target,
    interval: Duration,
) {
    let mut ticks = tokio::time::interval(interval);
    loop {
        ticks.tick().await;
        let started = Instant::now();
        let check = match client.get(&target.url).send().await {
            Ok(response) if response.status().is_success() => Check::Up {
                latency: started.elapsed(),
            },
            Ok(response) => Check::Down {
                reason: format!("HTTP {}", response.status().as_u16()),
            },
            Err(error) if error.is_timeout() => Check::Down {
                reason: "no answer in 5 seconds".into(),
            },
            Err(_) => Check::Down {
                reason: "not reachable".into(),
            },
        };
        monitor.record_check(&target.name, check, Utc::now());
    }
}

/// Listens to every subject of the environment with a plain subscription:
/// monitoring only reads, so it needs no durable consumer and never
/// acknowledges anything another service is waiting for.
async fn listen_forever(monitor: Monitor, url: String, environment: &'static str) {
    let subject = format!("amason.{environment}.>");
    loop {
        // The client reconnects by itself; its events keep the status true.
        let events = monitor.clone();
        let options = async_nats::ConnectOptions::new().event_callback(move |event| {
            let monitor = events.clone();
            async move {
                match event {
                    async_nats::Event::Connected => monitor.record_broker(true),
                    async_nats::Event::Disconnected | async_nats::Event::Closed => {
                        monitor.record_broker(false);
                    }
                    async_nats::Event::SlowConsumer(_) => {
                        eprintln!("monitoring: too slow, some events were not counted");
                    }
                    _ => {}
                }
            }
        });
        match options.connect(&url).await {
            Ok(client) => match client.subscribe(subject.clone()).await {
                Ok(mut messages) => {
                    monitor.record_broker(true);
                    while let Some(message) = messages.next().await {
                        monitor.record_event(message.subject.as_str(), Utc::now());
                    }
                }
                Err(error) => eprintln!("monitoring: could not subscribe: {error}"),
            },
            Err(error) => eprintln!("monitoring: NATS unavailable: {error}"),
        }
        monitor.record_broker(false);
        tokio::time::sleep(RECONNECT).await;
    }
}
