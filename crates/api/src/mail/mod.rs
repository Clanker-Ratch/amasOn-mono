//! Mail between employees (COM-01) and to external collaborators (COM-03).
//!
//! Layers as in the specification: `routes` declares the endpoints,
//! `handlers` maps HTTP to the service, `service` holds the rules and `repo`
//! is the only part that stores messages.

mod external;
mod handlers;
mod repo;
mod routes;
mod service;
mod transport;

pub use external::is_collaborator;
pub use repo::{InMemoryMessages, MessageRepo, Recipient, StoredMessage};
pub use routes::routes;
pub use service::MailService;
pub use transport::{
    MailTransport, OutgoingMail, RecordingTransport, SmtpConfig, SmtpTransport, TransportError,
};
