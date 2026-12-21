//! External mail: SMTP sending, IMAP polling and the parsing of incoming
//! messages (ADR 0007, ADR 0009).
//!
//! `mail-service` is the only process with the mail account credentials once the
//! split of ADR 0009 is complete. Until the event bus exists the API links
//! this crate and calls it in process, so behaviour does not change.

mod imap;
mod inbound;
mod mailbox;
mod transport;

pub use imap::ImapInbox;
pub use inbound::{
    Delivery, ImapConfig, InboundMail, Inbox, InboxError, MailSink, PollReport, SinkFuture,
    mailbox_for, mailbox_for_with, poll_once, poll_once_with, spawn_poller,
};
pub use mailbox::{
    Addresses, ClientAccess, MailboxConfig, MailboxError, MailboxFuture, Mailboxes,
    MemoryMailboxes, NewMail, SENT_FOLDER, StalwartMailboxes, StoredMail, Verdict,
    mailbox_password, read_mail,
};
pub use transport::{
    MailFile, MailTransport, OutgoingMail, RecordingTransport, SmtpConfig, SmtpTransport,
    TransportError,
};
