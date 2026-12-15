//! The real inbox: the project's Gmail account over IMAP with TLS.

use std::collections::HashSet;
use std::sync::Mutex;

use async_imap::Session;
use futures_util::TryStreamExt;
use mail_parser::{Address, MessageParser};
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, client::TlsStream};

use super::inbound::{ImapConfig, InboundMail, Inbox, InboxError, InboxFuture};
use domain::mail::{MAX_BODY_CHARS, MAX_SUBJECT_CHARS};

/// Messages read per pass, so a flooded account cannot stall the API.
const BATCH: usize = 20;

pub struct ImapInbox {
    config: ImapConfig,
    /// UIDs left unread on purpose, or that could not be parsed. Kept in
    /// memory: after a restart they are looked at once more and set aside again.
    aside: Mutex<HashSet<u32>>,
}

impl ImapInbox {
    pub fn new(config: ImapConfig) -> Self {
        Self {
            config,
            aside: Mutex::default(),
        }
    }

    fn aside(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.aside
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One connection per pass: it happens once a minute, and a session left
    /// open would have to survive Gmail's idle timeouts.
    async fn open(&self) -> Result<Session<TlsStream<TcpStream>>, InboxError> {
        let fail =
            |what: &str, error: &dyn std::fmt::Display| InboxError(format!("{what}: {error}"));
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        let tls = ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = ServerName::try_from(self.config.host.clone())
            .map_err(|error| fail("invalid IMAP host", &error))?;
        let tcp = TcpStream::connect((self.config.host.as_str(), self.config.port))
            .await
            .map_err(|error| fail("IMAP connection", &error))?;
        let stream = TlsConnector::from(std::sync::Arc::new(tls))
            .connect(name, tcp)
            .await
            .map_err(|error| fail("IMAP TLS", &error))?;
        let client = async_imap::Client::new(stream);
        client
            .login(&self.config.username, &self.config.password)
            .await
            .map_err(|(error, _)| fail("IMAP login", &error))
    }
}

impl Inbox for ImapInbox {
    fn fetch_unread(&self) -> InboxFuture<'_, Vec<InboundMail>> {
        Box::pin(async move {
            let fail = |error: async_imap::error::Error| InboxError(format!("IMAP: {error}"));
            let mut session = self.open().await?;
            session.select("INBOX").await.map_err(fail)?;
            let mut uids: Vec<u32> = session
                .uid_search("UNSEEN")
                .await
                .map_err(fail)?
                .into_iter()
                .collect();
            {
                let aside = self.aside();
                uids.retain(|uid| !aside.contains(uid));
            }
            uids.sort_unstable();
            uids.truncate(BATCH);
            let mut found = Vec::new();
            if !uids.is_empty() {
                let set = uids
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                // BODY.PEEK leaves the message unread until it is delivered.
                let fetches: Vec<_> = session
                    .uid_fetch(set, "BODY.PEEK[]")
                    .await
                    .map_err(fail)?
                    .try_collect()
                    .await
                    .map_err(fail)?;
                for fetch in &fetches {
                    match fetch
                        .uid
                        .zip(fetch.body())
                        .and_then(|(uid, raw)| parse(uid, raw))
                    {
                        Some(mail) => found.push(mail),
                        // Unreadable: skip it from now on, so it cannot stall the batch.
                        None => {
                            if let Some(uid) = fetch.uid {
                                self.aside().insert(uid);
                            }
                        }
                    }
                }
            }
            let _ = session.logout().await;
            Ok(found)
        })
    }

    fn set_aside(&self, ids: Vec<u32>) {
        self.aside().extend(ids);
    }

    fn mark_read(&self, ids: Vec<u32>) -> InboxFuture<'_, ()> {
        Box::pin(async move {
            let fail = |error: async_imap::error::Error| InboxError(format!("IMAP: {error}"));
            let mut session = self.open().await?;
            session.select("INBOX").await.map_err(fail)?;
            let set = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
            let _updates: Vec<_> = session
                .uid_store(set, "+FLAGS (\\Seen)")
                .await
                .map_err(fail)?
                .try_collect()
                .await
                .map_err(fail)?;
            let _ = session.logout().await;
            Ok(())
        })
    }
}

/// Turns the raw message into what the mail service needs. A message that
/// cannot be parsed or has no sender is skipped and stays unread.
fn parse(uid: u32, raw: &[u8]) -> Option<InboundMail> {
    let message = MessageParser::default().parse(raw)?;
    let from = addresses(message.from()).into_iter().next()?;
    let mut recipients = addresses(message.to());
    recipients.extend(addresses(message.cc()));
    // Gmail keeps the address the message was really sent to here, also when
    // it arrived through a list or a bcc.
    for header in message.header_values("Delivered-To") {
        if let Some(text) = header.as_text() {
            recipients.push(text.trim().to_lowercase());
        }
    }
    let subject = message.subject().unwrap_or("").trim();
    let subject = if subject.is_empty() {
        "(no subject)"
    } else {
        subject
    };
    let body = message.body_text(0).unwrap_or_default();
    Some(InboundMail {
        id: uid,
        from,
        recipients,
        subject: subject.chars().take(MAX_SUBJECT_CHARS).collect(),
        body: if body.trim().is_empty() {
            "(empty message)".to_owned()
        } else {
            body.chars().take(MAX_BODY_CHARS).collect()
        },
    })
}

fn addresses(address: Option<&Address<'_>>) -> Vec<String> {
    address
        .map(|address| {
            address
                .iter()
                .filter_map(|entry| entry.address())
                .map(|address| address.trim().to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sender_recipients_and_text() {
        let raw = b"From: Partner <Partner@Example.com>\r\nTo: amason.project+sales@gmail.com\r\nDelivered-To: amason.project+sales@gmail.com\r\nSubject: Re: Offer\r\n\r\nThanks!\r\n";
        let mail = parse(7, raw).unwrap();
        assert_eq!(mail.id, 7);
        assert_eq!(mail.from, "partner@example.com");
        assert!(
            mail.recipients
                .contains(&"amason.project+sales@gmail.com".to_owned())
        );
        assert_eq!(mail.subject, "Re: Offer");
        assert_eq!(mail.body.trim(), "Thanks!");
    }

    #[test]
    fn skips_a_message_without_sender() {
        assert!(parse(1, b"Subject: x\r\n\r\nbody").is_none());
    }
}
