//! Mail between employees (COM-01), to external collaborators (COM-03) and
//! from outside (COM-04).
//!
//! Layers as in the specification: `routes` declares the endpoints,
//! `handlers` maps HTTP to the service, `service` holds the rules and `repo`
//! is the only part that stores messages.

mod external;
mod handlers;
mod repo;
mod routes;
mod service;

pub use external::is_collaborator;
pub use mail_service::{
    Delivery, ImapConfig, ImapInbox, InboundMail, Inbox, InboxError, MailFile, MailSink,
    MailTransport, OutgoingMail, PollReport, RecordingTransport, SmtpConfig, SmtpTransport,
    TransportError, mailbox_for, poll_once, spawn_poller,
};
pub use repo::{
    InMemoryMessages, MariaDbMessages, MessageRepo, NewAttachment, Recipient, StoredAttachment,
    StoredMessage,
};
pub use routes::routes;
pub use service::{IncomingMail, MailService};
