//! Internal mail between employees (COM-01).
//!
//! Layers as in the specification: `routes` declares the endpoints,
//! `handlers` maps HTTP to the service, `service` holds the rules and `repo`
//! is the only part that stores messages.

mod handlers;
mod repo;
mod routes;
mod service;

pub use repo::{InMemoryMessages, MessageRepo, Recipient, StoredMessage};
pub use routes::routes;
pub use service::MailService;
