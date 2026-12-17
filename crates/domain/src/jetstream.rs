//! JetStream transport for the shared event catalogue (ADR 0009).

use std::{error::Error, future::Future, time::Duration};

use async_nats::jetstream::{self, AckKind, consumer::pull, stream};
use futures_util::StreamExt;

use crate::events::StoredEvent;

pub type BrokerError = Box<dyn Error + Send + Sync>;

const STREAM: &str = "AMASON";
const ATTEMPTS: i64 = 5;

#[derive(Clone, Copy, Debug)]
pub enum Environment {
    Dev,
    Prod,
}

impl Environment {
    fn name(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Prod => "prod",
        }
    }
}

#[derive(Clone)]
pub struct Broker {
    context: jetstream::Context,
    stream: jetstream::stream::Stream,
    environment: Environment,
}

impl Broker {
    pub async fn connect(url: &str, environment: Environment) -> Result<Self, BrokerError> {
        let client = async_nats::connect(url).await?;
        let context = jetstream::new(client);
        let stream = context
            .get_or_create_stream(stream::Config {
                name: STREAM.into(),
                subjects: vec!["amason.dev.>".into(), "amason.prod.>".into()],
                ..Default::default()
            })
            .await?;
        Ok(Self {
            context,
            stream,
            environment,
        })
    }

    pub async fn publish(&self, id: u64, kind: &str, payload: Vec<u8>) -> Result<(), BrokerError> {
        if !kind.split('.').all(valid_token) || kind.starts_with("dlq.") {
            return Err("Invalid business event subject".into());
        }
        let subject = self.subject(kind);
        let stable_id = format!("{}:{id}", self.environment.name());
        self.send(subject, &stable_id, payload).await
    }

    async fn send(
        &self,
        subject: String,
        stable_id: &str,
        payload: Vec<u8>,
    ) -> Result<(), BrokerError> {
        let mut headers = async_nats::HeaderMap::new();
        headers.insert("Nats-Msg-Id", stable_id);
        self.context
            .publish_with_headers(subject, headers, payload.into())
            .await?
            .await?;
        Ok(())
    }

    fn subject(&self, suffix: &str) -> String {
        format!("amason.{}.{suffix}", self.environment.name())
    }

    /// The handler must commit its effects before returning Ok. A durable
    /// pull consumer survives restarts and can redeliver after a lost ack.
    pub async fn consume<Handle, Handled>(
        &self,
        name: &str,
        kind: &str,
        handle: Handle,
    ) -> Result<(), BrokerError>
    where
        Handle: Fn(StoredEvent) -> Handled,
        Handled: Future<Output = Result<(), BrokerError>>,
    {
        if !valid_token(name) || !kind.split('.').all(valid_token) || kind.starts_with("dlq.") {
            return Err("Invalid event consumer name or subject".into());
        }
        let durable = format!(
            "{}-{name}-{}",
            self.environment.name(),
            kind.replace('.', "-")
        );
        let consumer: jetstream::consumer::PullConsumer = self
            .stream
            .get_or_create_consumer(
                &durable,
                pull::Config {
                    durable_name: Some(durable.clone()),
                    filter_subject: self.subject(kind),
                    ack_wait: Duration::from_secs(30),
                    // Once the handler reaches its application retry limit it
                    // only retries the dead-letter write until the broker acks it.
                    max_deliver: -1,
                    max_ack_pending: 1,
                    ..Default::default()
                },
            )
            .await?;
        let mut messages = consumer.messages().await?;

        while let Some(message) = messages.next().await {
            let message = message?;
            let info = message.info()?;
            let delivery = info.delivered;
            let sequence = info.stream_sequence;
            let envelope = serde_json::from_slice::<serde_json::Value>(&message.payload)
                .ok()
                .filter(|payload| {
                    payload.get("type").and_then(serde_json::Value::as_str) == Some(kind)
                })
                .and_then(|payload| serde_json::from_value::<StoredEvent>(payload).ok());
            let retry = match envelope {
                Some(event) if event.id > 0 && delivery <= ATTEMPTS => {
                    if handle(event).await.is_ok() {
                        message.double_ack().await?;
                        continue;
                    }
                    delivery < ATTEMPTS
                }
                _ => false,
            };
            if retry {
                message
                    .ack_with(AckKind::Nak(Some(Duration::from_secs(2))))
                    .await?;
                continue;
            }

            let subject = self.subject(&format!("dlq.{name}.{kind}"));
            let dead_id = format!("dead:{durable}:{sequence}");
            self.send(subject, &dead_id, message.payload.to_vec())
                .await?;
            message.double_ack().await?;
        }
        Err("JetStream consumer ended".into())
    }
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}
