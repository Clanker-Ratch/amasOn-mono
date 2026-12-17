//! Delivery of external mail (COM-03).
//!
//! Sending sits behind [`MailTransport`] so tests and local development can
//! use a fake, as the specification requires for every external integration.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// A message ready to leave the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingMail {
    /// Corporate address of the employee who wrote it.
    pub sender: String,
    /// Addresses of active collaborators, already checked by the service.
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    /// Files already checked against the limits of COM-09.
    pub attachments: Vec<MailFile>,
}

/// A file attached to a message, going out or coming in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFile {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// Why a message could not be delivered. The detail is for the log only.
#[derive(Debug)]
pub struct TransportError(pub String);

/// Boxed so the trait can be used as `dyn` in the shared application state.
pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), TransportError>> + Send + 'a>>;

pub trait MailTransport: Send + Sync + 'static {
    fn send(&self, mail: OutgoingMail) -> SendFuture<'_>;
}

/// How the SMTP connection is secured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Explicit TLS on port 587 (Gmail).
    StartTls,
    /// No TLS, for Mailpit in local development.
    None,
}

/// Settings of the project's mail account, read from the environment.
#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: SmtpSecurity,
    pub credentials: Option<(String, String)>,
    /// The Gmail address. It is the `From` of every message, because Gmail
    /// rewrites any other sender.
    pub account: String,
}

impl SmtpConfig {
    /// Returns `Ok(None)` when `MAIL_SMTP_HOST` is unset: external mail is
    /// then switched off and sending answers 503.
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let Some(host) = non_empty("MAIL_SMTP_HOST") else {
            return Ok(None);
        };
        let security = match non_empty("MAIL_SMTP_SECURITY").as_deref() {
            None | Some("starttls") => SmtpSecurity::StartTls,
            Some("none") => SmtpSecurity::None,
            Some(_) => return Err("MAIL_SMTP_SECURITY must be starttls or none"),
        };
        let port = match non_empty("MAIL_SMTP_PORT") {
            Some(port) => port
                .parse()
                .map_err(|_| "MAIL_SMTP_PORT must be a port number")?,
            None => 587,
        };
        let credentials = match (
            non_empty("MAIL_SMTP_USERNAME"),
            non_empty("MAIL_SMTP_PASSWORD"),
        ) {
            (Some(user), Some(password)) => Some((user, password)),
            (None, None) => None,
            _ => return Err("MAIL_SMTP_USERNAME and MAIL_SMTP_PASSWORD must be set together"),
        };
        let account = non_empty("MAIL_ACCOUNT_ADDRESS")
            .ok_or("MAIL_ACCOUNT_ADDRESS must be set when MAIL_SMTP_HOST is")?;
        Ok(Some(Self {
            host,
            port,
            security,
            credentials,
            account,
        }))
    }
}

fn non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Sends through the project's Gmail account with `lettre`.
pub struct SmtpTransport {
    mailer: AsyncSmtpTransport<Tokio1Executor>,
    account: String,
}

impl SmtpTransport {
    pub fn new(config: &SmtpConfig) -> Result<Self, &'static str> {
        let builder = match config.security {
            SmtpSecurity::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)
                    .map_err(|_| "MAIL_SMTP_HOST is not a valid host name")?
            }
            SmtpSecurity::None => {
                AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host)
            }
        };
        let builder = builder.port(config.port);
        let builder = match &config.credentials {
            Some((user, password)) => {
                builder.credentials(Credentials::new(user.clone(), password.clone()))
            }
            None => builder,
        };
        Ok(Self {
            mailer: builder.build(),
            account: config.account.clone(),
        })
    }
}

impl MailTransport for SmtpTransport {
    fn send(&self, mail: OutgoingMail) -> SendFuture<'_> {
        Box::pin(async move {
            let message = build_message(&self.account, &mail)?;
            self.mailer
                .send(message)
                .await
                .map(|_| ())
                .map_err(|error| TransportError(error.to_string()))
        })
    }
}

/// Builds the RFC 5322 message. `From` is the project account and `Reply-To`
/// is its `+` alias for the sender's mailbox, so a reply comes back to the
/// IMAP reader (COM-04) and reaches that employee.
pub fn build_message(account: &str, mail: &OutgoingMail) -> Result<Message, TransportError> {
    let invalid = |what: &str| TransportError(format!("invalid {what} address"));
    let mut builder = Message::builder()
        .from(account.parse::<Mailbox>().map_err(|_| invalid("account"))?)
        .subject(mail.subject.clone());
    if let Some(alias) = plus_alias(account, &mail.sender) {
        builder = builder.reply_to(alias.parse::<Mailbox>().map_err(|_| invalid("reply"))?);
    }
    for recipient in &mail.to {
        builder = builder.to(recipient
            .parse::<Mailbox>()
            .map_err(|_| invalid("recipient"))?);
    }
    if mail.attachments.is_empty() {
        return builder
            .header(ContentType::TEXT_PLAIN)
            .body(mail.body.clone())
            .map_err(|error| TransportError(error.to_string()));
    }
    let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(mail.body.clone()));
    for file in &mail.attachments {
        let kind = ContentType::parse(&file.mime_type)
            .map_err(|_| TransportError("invalid attachment type".to_owned()))?;
        parts = parts.singlepart(Attachment::new(file.name.clone()).body(file.bytes.clone(), kind));
    }
    builder
        .multipart(parts)
        .map_err(|error| TransportError(error.to_string()))
}

/// `account+local@domain` for a corporate address `local@...`.
pub fn plus_alias(account: &str, corporate: &str) -> Option<String> {
    let (account_local, domain) = account.split_once('@')?;
    let (local, _) = corporate.split_once('@')?;
    Some(format!("{account_local}+{local}@{domain}"))
}

/// Keeps what would have been sent. Used by tests and by an API started
/// without SMTP settings in tests.
#[derive(Debug, Default)]
pub struct RecordingTransport {
    sent: Mutex<Vec<OutgoingMail>>,
    fail: bool,
}

impl RecordingTransport {
    /// A transport whose every delivery fails.
    pub fn failing() -> Self {
        Self {
            sent: Mutex::default(),
            fail: true,
        }
    }

    pub fn sent(&self) -> Vec<OutgoingMail> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl MailTransport for RecordingTransport {
    fn send(&self, mail: OutgoingMail) -> SendFuture<'_> {
        Box::pin(async move {
            if self.fail {
                return Err(TransportError("simulated failure".to_owned()));
            }
            self.sent
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(mail);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail() -> OutgoingMail {
        OutgoingMail {
            sender: "sales@amason.com".to_owned(),
            to: vec!["partner@example.com".to_owned()],
            subject: "Hello".to_owned(),
            body: "Body".to_owned(),
            attachments: Vec::new(),
        }
    }

    #[test]
    fn replies_are_routed_to_the_sender_mailbox_by_plus_alias() {
        assert_eq!(
            plus_alias("amason.project@gmail.com", "sales@amason.com").as_deref(),
            Some("amason.project+sales@gmail.com")
        );
    }

    #[test]
    fn builds_a_message_from_the_account_with_reply_to_the_alias() {
        let message = build_message("amason.project@gmail.com", &mail()).unwrap();
        let text = String::from_utf8(message.formatted()).unwrap();
        assert!(text.contains("From: amason.project@gmail.com"));
        assert!(text.contains("Reply-To: amason.project+sales@gmail.com"));
        assert!(text.contains("To: partner@example.com"));
        assert!(text.contains("Subject: Hello"));
    }

    #[test]
    fn attachments_travel_as_parts_of_a_mixed_message() {
        let mut with_file = mail();
        with_file.attachments = vec![MailFile {
            name: "offer.pdf".to_owned(),
            mime_type: "application/pdf".to_owned(),
            bytes: b"%PDF-1.4".to_vec(),
        }];
        let message = build_message("amason.project@gmail.com", &with_file).unwrap();
        let text = String::from_utf8(message.formatted()).unwrap();
        assert!(text.contains("multipart/mixed"));
        assert!(text.contains("Content-Type: application/pdf"));
        assert!(text.contains("filename=\"offer.pdf\""));
        assert!(text.contains("Body"));
    }

    #[test]
    fn rejects_an_invalid_recipient_address() {
        let mut bad = mail();
        bad.to = vec!["not an address".to_owned()];
        assert!(build_message("amason.project@gmail.com", &bad).is_err());
    }
}
