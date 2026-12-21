//! Mail between employees (COM-01), to external collaborators (COM-03) and
//! from outside (COM-04).
//!
//! Layers as in the specification: `routes` declares the endpoints,
//! `handlers` maps HTTP to the service and `service` holds the rules. The
//! messages are only in each employee's mailbox on the mail server
//! (`mail_service::Mailboxes`), never in the database.

mod accounts;
mod allowlist;
mod external;
mod handlers;
mod hook;
mod routes;
mod service;

pub use accounts::{SYNC_INTERVAL, Synced, spawn_account_sync, sync_accounts};
pub use external::is_collaborator;
pub use mail_service::{
    Addresses, MailFile, MailTransport, MailboxConfig, MailboxError, MailboxFuture, Mailboxes,
    MemoryMailboxes, NewMail, OutgoingMail, RecordingTransport, SmtpConfig, SmtpTransport,
    StalwartMailboxes, StoredMail, TransportError, Verdict,
};
pub use routes::routes;
pub use service::MailService;
