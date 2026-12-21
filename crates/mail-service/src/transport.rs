//! Delivery of external mail (COM-03).
//!
//! Sending sits behind [`MailTransport`] so tests and local development can
//! use a fake, as the specification requires for every external integration.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use lettre::address::Envelope;
use lettre::message::MessageBuilder;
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
    /// The account that authenticates. With Gmail it is the `From` of every
    /// message, because Gmail rewrites any other sender.
    pub account: String,
    /// Domain of the employees' public addresses on the own mail server
    /// (`amas0n.me`). With it, `From` is the employee's own address on that
    /// domain; without it, the account with a `+` alias in `Reply-To`.
    pub public_domain: Option<String>,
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
            public_domain: non_empty("MAIL_PUBLIC_DOMAIN").map(|domain| domain.to_lowercase()),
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
    public_domain: Option<String>,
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
            public_domain: config.public_domain.clone(),
        })
    }
}

impl MailTransport for SmtpTransport {
    fn send(&self, mail: OutgoingMail) -> SendFuture<'_> {
        Box::pin(async move {
            let message = build_message_with(&self.account, self.public_domain.as_deref(), &mail)?;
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
#[cfg(test)]
pub fn build_message(account: &str, mail: &OutgoingMail) -> Result<Message, TransportError> {
    build_message_with(account, None, mail)
}

/// Like [`build_message`], but with the own mail server (`public_domain`):
/// `From` is the employee's address on that domain (the local part of the
/// corporate address), so replies go straight to them. The envelope sender
/// stays the account, which is the only address the server lets it use.
pub fn build_message_with(
    account: &str,
    public_domain: Option<&str>,
    mail: &OutgoingMail,
) -> Result<Message, TransportError> {
    let invalid = |what: &str| TransportError(format!("invalid {what} address"));
    let account_box = account.parse::<Mailbox>().map_err(|_| invalid("account"))?;
    let mut recipients = Vec::with_capacity(mail.to.len());
    for recipient in &mail.to {
        recipients.push(
            recipient
                .parse::<Mailbox>()
                .map_err(|_| invalid("recipient"))?,
        );
    }
    let mut builder = Message::builder().subject(mail.subject.clone());
    match public_domain {
        Some(domain) => {
            let address = public_address(&mail.sender, domain).ok_or_else(|| invalid("sender"))?;
            let envelope = Envelope::new(
                Some(account_box.email.clone()),
                recipients.iter().map(|to| to.email.clone()).collect(),
            )
            .map_err(|error| TransportError(error.to_string()))?;
            builder = builder
                .from(address.parse::<Mailbox>().map_err(|_| invalid("sender"))?)
                .envelope(envelope);
        }
        None => {
            builder = builder.from(account_box);
            if let Some(alias) = plus_alias(account, &mail.sender) {
                builder = builder.reply_to(alias.parse::<Mailbox>().map_err(|_| invalid("reply"))?);
            }
        }
    }
    for recipient in recipients {
        builder = builder.to(recipient);
    }
    with_content(builder, &mail.body, &mail.attachments)
}

/// Ends a message with its text and, if any, its files.
pub(crate) fn with_content(
    builder: MessageBuilder,
    body: &str,
    attachments: &[MailFile],
) -> Result<Message, TransportError> {
    if attachments.is_empty() {
        return builder
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_owned())
            .map_err(|error| TransportError(error.to_string()));
    }
    let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(body.to_owned()));
    for file in attachments {
        let kind = ContentType::parse(&file.mime_type)
            .map_err(|_| TransportError("invalid attachment type".to_owned()))?;
        parts = parts.singlepart(Attachment::new(file.name.clone()).body(file.bytes.clone(), kind));
    }
    builder
        .multipart(parts)
        .map_err(|error| TransportError(error.to_string()))
}

/// `local@public_domain` for a corporate address `local@...`.
pub fn public_address(corporate: &str, public_domain: &str) -> Option<String> {
    let (local, _) = corporate.split_once('@')?;
    (!local.is_empty()).then(|| format!("{}@{public_domain}", local.to_lowercase()))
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
    fn with_the_own_server_the_employee_sends_from_their_public_address() {
        let message = build_message_with("amason@amas0n.me", Some("amas0n.me"), &mail()).unwrap();
        let headers = String::from_utf8(message.formatted()).unwrap();
        assert!(headers.contains("From: sales@amas0n.me"));
        assert!(!headers.contains("Reply-To"));
        // The server only lets the account use its own address as sender.
        let envelope = message.envelope();
        assert_eq!(
            envelope.from().map(ToString::to_string).as_deref(),
            Some("amason@amas0n.me")
        );
        assert_eq!(envelope.to()[0].to_string(), "partner@example.com");
    }

    #[test]
    fn the_public_address_keeps_the_local_part_of_the_corporate_one() {
        assert_eq!(
            public_address("Logistica@amason.com", "dev.amas0n.me").as_deref(),
            Some("logistica@dev.amas0n.me")
        );
        assert_eq!(public_address("no-at-sign", "amas0n.me"), None);
        assert_eq!(public_address("@amason.com", "amas0n.me"), None);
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

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    /// A minimal SMTP server on a local port. It answers `reject_rcpt` to
    /// RCPT TO when set and returns the raw message it received on DATA.
    async fn smtp_server(
        reject_rcpt: Option<&'static str>,
    ) -> (u16, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            write.write_all(b"220 test ESMTP\r\n").await.unwrap();
            let mut data = String::new();
            let mut in_data = false;
            while let Ok(Some(line)) = lines.next_line().await {
                if in_data {
                    if line == "." {
                        in_data = false;
                        write.write_all(b"250 queued\r\n").await.unwrap();
                    } else {
                        data.push_str(&line);
                        data.push('\n');
                    }
                    continue;
                }
                let command = line.to_uppercase();
                let reply: &[u8] = if command.starts_with("EHLO") || command.starts_with("HELO") {
                    b"250 test\r\n"
                } else if command.starts_with("RCPT") {
                    match reject_rcpt {
                        Some(reply) => reply.as_bytes(),
                        None => b"250 ok\r\n",
                    }
                } else if command.starts_with("DATA") {
                    in_data = true;
                    b"354 go ahead\r\n"
                } else if command.starts_with("QUIT") {
                    write.write_all(b"221 bye\r\n").await.unwrap();
                    break;
                } else {
                    b"250 ok\r\n"
                };
                write.write_all(reply).await.unwrap();
            }
            data
        });
        (port, task)
    }

    fn local_transport(port: u16) -> SmtpTransport {
        SmtpTransport::new(&SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            security: SmtpSecurity::None,
            credentials: None,
            account: "amason.project@gmail.com".into(),
            public_domain: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn sends_the_message_to_an_smtp_server() {
        let (port, server) = smtp_server(None).await;
        local_transport(port).send(mail()).await.unwrap();

        let received = server.await.unwrap();
        assert!(received.contains("From: amason.project@gmail.com"));
        assert!(received.contains("Reply-To:"));
        assert!(received.contains("Subject:"));
    }

    #[tokio::test]
    async fn sends_attachments_over_smtp() {
        let (port, server) = smtp_server(None).await;
        let mut with_file = mail();
        with_file.attachments = vec![MailFile {
            name: "invoice.pdf".into(),
            mime_type: "application/pdf".into(),
            bytes: b"%PDF-1.4".to_vec(),
        }];
        local_transport(port).send(with_file).await.unwrap();

        let received = server.await.unwrap();
        assert!(received.contains("multipart/mixed"));
        assert!(received.contains("invoice.pdf"));
    }

    #[tokio::test]
    async fn a_rejected_recipient_is_a_delivery_error() {
        let (port, _server) = smtp_server(Some("550 no such user\r\n")).await;
        let error = local_transport(port).send(mail()).await.unwrap_err();
        assert!(!error.0.is_empty());
    }

    #[tokio::test]
    async fn an_unreachable_server_is_a_delivery_error() {
        // Nothing listens on port 1.
        assert!(local_transport(1).send(mail()).await.is_err());
    }

    #[tokio::test]
    async fn an_invalid_message_is_refused_before_connecting() {
        let mut bad = mail();
        bad.to = vec!["not an address".into()];
        // Port 1 is closed: the error must come from building the message.
        let error = local_transport(1).send(bad).await.unwrap_err();
        assert_eq!(error.0, "invalid recipient address");
    }

    #[test]
    fn rejects_an_invalid_attachment_type_and_account() {
        let mut bad = mail();
        bad.attachments = vec![MailFile {
            name: "x".into(),
            mime_type: "not a type".into(),
            bytes: vec![1],
        }];
        assert_eq!(
            build_message("amason.project@gmail.com", &bad)
                .unwrap_err()
                .0,
            "invalid attachment type"
        );
        assert_eq!(
            build_message("not an address", &mail()).unwrap_err().0,
            "invalid account address"
        );
    }

    #[test]
    fn a_secure_transport_with_credentials_can_be_built() {
        let secure = |host: &str| {
            SmtpTransport::new(&SmtpConfig {
                host: host.into(),
                port: 587,
                security: SmtpSecurity::StartTls,
                credentials: Some(("user".into(), "secret".into())),
                account: "amason.project@gmail.com".into(),
                public_domain: None,
            })
        };
        assert!(secure("smtp.gmail.com").is_ok());
    }

    #[test]
    fn the_alias_needs_two_valid_addresses() {
        assert_eq!(plus_alias("no-at-sign", "sales@amason.com"), None);
        assert_eq!(plus_alias("amason.project@gmail.com", "no-at-sign"), None);
    }

    #[tokio::test]
    async fn the_recording_transport_keeps_mail_in_order_and_can_fail() {
        let recorder = RecordingTransport::default();
        let mut second = mail();
        second.subject = "second".into();
        recorder.send(mail()).await.unwrap();
        recorder.send(second).await.unwrap();
        assert_eq!(recorder.sent().len(), 2);
        assert_eq!(recorder.sent()[1].subject, "second");

        let failing = RecordingTransport::failing();
        assert!(failing.send(mail()).await.is_err());
        assert!(failing.sent().is_empty());
    }
}
