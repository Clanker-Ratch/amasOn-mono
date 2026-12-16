//! Mail between employees (COM-01), to external collaborators (COM-03) and
//! from outside (COM-04).
//!
//! Layers as in the specification: `routes` declares the endpoints,
//! `handlers` maps HTTP to the service, `service` holds the rules and `repo`
//! is the only part that stores messages.

mod external;
mod handlers;
mod imap;
mod inbound;
mod repo;
mod routes;
mod service;
mod transport;

pub use external::is_collaborator;
pub use imap::ImapInbox;
pub use inbound::{
    Delivery, ImapConfig, InboundMail, Inbox, InboxError, MailSink, PollReport, mailbox_for,
    poll_once, spawn_poller,
};
pub use repo::{InMemoryMessages, MessageRepo, Recipient, StoredMessage};
pub use routes::routes;
pub use service::{IncomingMail, MailService};
pub use transport::{
    MailTransport, OutgoingMail, RecordingTransport, SmtpConfig, SmtpTransport, TransportError,
};
