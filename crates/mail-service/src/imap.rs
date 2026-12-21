//! The real inbox: the project's account (Gmail or the own mail server) over
//! IMAP with TLS.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use async_imap::Session;
use futures_util::TryStreamExt;
use mail_parser::{Address, MessageParser, MimeHeaders};
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, client::TlsStream};

use crate::MailFile;
use crate::inbound::{ImapConfig, InboundMail, Inbox, InboxError, InboxFuture, MAX_FAILURES};
use domain::mail::{MAX_BODY_CHARS, MAX_SUBJECT_CHARS};

/// Messages read per pass, so a flooded account cannot stall the API.
const BATCH: usize = 20;

pub struct ImapInbox {
    config: ImapConfig,
    /// UIDs left unread on purpose, or that could not be parsed. Kept in
    /// memory: after a restart they are looked at once more and set aside again.
    aside: Mutex<HashSet<u32>>,
    /// Failed deliveries per UID, until it reaches [`MAX_FAILURES`].
    failures: Mutex<HashMap<u32, u8>>,
}

impl ImapInbox {
    pub fn new(config: ImapConfig) -> Self {
        Self {
            config,
            aside: Mutex::default(),
            failures: Mutex::default(),
        }
    }

    fn aside(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.aside
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One connection per pass and one per wait: a session left open between
    /// them would have to survive the server's idle timeouts.
    async fn open(&self) -> Result<Session<TlsStream<TcpStream>>, InboxError> {
        connect(
            &self.config.host,
            self.config.port,
            &self.config.username,
            &self.config.password,
        )
        .await
    }
}

/// An IMAP session over TLS, logged in as `username`.
pub(crate) async fn connect(
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<Session<TlsStream<TcpStream>>, InboxError> {
    let fail = |what: &str, error: &dyn std::fmt::Display| InboxError(format!("{what}: {error}"));
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    // rustls 0.23.49 (needed by the FTP server's libunftp, #548) deprecates
    // the ring provider the whole workspace uses.
    #[allow(deprecated)]
    let tls = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name =
        ServerName::try_from(host.to_owned()).map_err(|error| fail("invalid IMAP host", &error))?;
    let tcp = TcpStream::connect((host, port))
        .await
        .map_err(|error| fail("IMAP connection", &error))?;
    let stream = TlsConnector::from(std::sync::Arc::new(tls))
        .connect(name, tcp)
        .await
        .map_err(|error| fail("IMAP TLS", &error))?;
    let client = async_imap::Client::new(stream);
    client
        .login(username, password)
        .await
        .map_err(|(error, _)| fail("IMAP login", &error))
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
                        .and_then(|(uid, raw)| parse_with(uid, raw, &self.config.verifier))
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

    fn note_failure(&self, id: u32) {
        let mut failures = self
            .failures
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let count = failures.entry(id).or_default();
        *count += 1;
        if *count >= MAX_FAILURES {
            failures.remove(&id);
            drop(failures);
            self.aside().insert(id);
        }
    }

    /// IMAP IDLE: the server tells the open session when mail arrives, so a
    /// message is read within seconds instead of at the next periodic pass.
    /// Unread mail that is not set aside ends the wait at once: it may have
    /// arrived between the last pass and the IDLE command.
    fn wait_for_mail(&self, max: Duration) -> InboxFuture<'_, ()> {
        Box::pin(async move {
            let fail = |error: async_imap::error::Error| InboxError(format!("IMAP IDLE: {error}"));
            let mut session = self.open().await?;
            session.select("INBOX").await.map_err(fail)?;
            let pending = session
                .uid_search("UNSEEN")
                .await
                .map_err(fail)?
                .into_iter()
                .any(|uid| !self.aside().contains(&uid));
            if pending {
                let _ = session.logout().await;
                return Ok(());
            }
            let mut idle = session.idle();
            idle.init().await.map_err(fail)?;
            let (wait, _stop) = idle.wait_with_timeout(max);
            // New data, a timeout or an interrupt all end the wait the same way.
            wait.await.map_err(fail)?;
            let mut session = idle.done().await.map_err(fail)?;
            let _ = session.logout().await;
            Ok(())
        })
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
fn parse_with(uid: u32, raw: &[u8], verifier: &str) -> Option<InboundMail> {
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
    let attachments = message
        .attachments()
        .map(|part| MailFile {
            name: part.attachment_name().unwrap_or("attachment").to_owned(),
            mime_type: part
                .content_type()
                .map_or_else(String::new, |kind| match kind.subtype() {
                    Some(subtype) => format!("{}/{subtype}", kind.ctype()),
                    None => kind.ctype().to_owned(),
                }),
            bytes: part.contents().to_vec(),
        })
        .collect();
    // The receiving server adds its verdict on top of the headers; any lower
    // one may be the sender's own and is not trusted.
    let verdict = message
        .header_values("Authentication-Results")
        .next()
        .and_then(|value| value.as_text());
    let authenticated = verdict.is_some_and(|verdict| vouches_for_with(verdict, &from, verifier));
    let checks = verdict.map_or_else(|| "no verdict".to_owned(), checks_of);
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
        attachments,
        authenticated,
        checks,
    })
}

/// The server that adds the verdict when `MAIL_VERIFIER` is not set: Gmail.
pub const DEFAULT_VERIFIER: &str = "mx.google.com";

/// [`parse_with`] with Gmail's verifier, for the tests.
#[cfg(test)]
fn parse(uid: u32, raw: &[u8]) -> Option<InboundMail> {
    parse_with(uid, raw, DEFAULT_VERIFIER)
}

/// [`vouches_for_with`] with Gmail's verifier, for the tests.
#[cfg(test)]
fn vouches_for(verdict: &str, from: &str) -> bool {
    vouches_for_with(verdict, from, DEFAULT_VERIFIER)
}

/// Whether an `Authentication-Results` header written by `verifier` (RFC 8601)
/// proves that `from` really sent the message: DMARC passed for its domain,
/// or DKIM or SPF passed for that same domain.
pub(crate) fn vouches_for_with(verdict: &str, from: &str, verifier_name: &str) -> bool {
    let Some((_, domain)) = from.rsplit_once('@') else {
        return false;
    };
    let domain = domain.to_lowercase();
    let text = without_comments(verdict);
    let mut parts = text.split(';');
    let verifier = parts.next().unwrap_or("").trim().to_lowercase();
    if verifier.split_whitespace().next() != Some(verifier_name.to_lowercase().as_str()) {
        return false;
    }
    let domain_of = |value: &str| {
        value
            .rsplit_once('@')
            .map_or(value, |(_, domain)| domain)
            .to_lowercase()
    };
    parts.any(|result| {
        let mut tokens = result.split_whitespace();
        let Some((method, outcome)) = tokens.next().and_then(|first| first.split_once('=')) else {
            return false;
        };
        if !outcome.eq_ignore_ascii_case("pass") {
            return false;
        }
        let properties: HashMap<String, String> = tokens
            .filter_map(|token| token.split_once('='))
            .map(|(key, value)| (key.to_lowercase(), value.to_owned()))
            .collect();
        let names = |keys: &[&str]| {
            keys.iter()
                .filter_map(|key| properties.get(*key))
                .any(|value| domain_of(value) == domain)
        };
        match method.to_lowercase().as_str() {
            "dmarc" => names(&["header.from"]),
            "dkim" => names(&["header.d", "header.i"]),
            "spf" => names(&["smtp.mailfrom"]),
            _ => false,
        }
    })
}

/// The verdict without its comments: `(p=NONE sp=NONE)` or the sender's
/// address in the SPF comment carry nothing we check.
fn without_comments(verdict: &str) -> String {
    let mut text = String::with_capacity(verdict.len());
    let mut depth = 0usize;
    for c in verdict.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    text
}

/// Longest summary of the checks kept for the log: the header may come from
/// the sender when Gmail's verdict is missing.
const MAX_CHECKS_CHARS: usize = 200;

/// Who wrote the verdict and each method with its result, such as
/// `mx.google.com: dkim=pass spf=softfail dmarc=fail`. For the log, so it
/// says which check failed; it never holds an address.
fn checks_of(verdict: &str) -> String {
    let text = without_comments(verdict);
    let mut parts = text.split(';');
    let verifier = parts
        .next()
        .and_then(|first| first.split_whitespace().next())
        .unwrap_or("unknown")
        .to_lowercase();
    let results: Vec<String> = parts
        .filter_map(|result| result.split_whitespace().next())
        .filter(|method| method.contains('='))
        .map(str::to_lowercase)
        .collect();
    let summary = if results.is_empty() {
        format!("{verifier}: no results")
    } else {
        format!("{verifier}: {}", results.join(" "))
    };
    summary.chars().take(MAX_CHECKS_CHARS).collect()
}

pub(crate) fn addresses(address: Option<&Address<'_>>) -> Vec<String> {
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
        assert!(mail.attachments.is_empty());
    }

    #[test]
    fn reads_attached_files_with_their_name_and_type() {
        let raw = b"From: partner@example.com\r\nTo: amason.project+sales@gmail.com\r\nSubject: Invoice\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nSee attached.\r\n--b\r\nContent-Type: application/pdf; name=\"invoice.pdf\"\r\nContent-Disposition: attachment; filename=\"invoice.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQ=\r\n--b--\r\n";
        let mail = parse(3, raw).unwrap();
        assert_eq!(mail.body.trim(), "See attached.");
        assert_eq!(
            mail.attachments,
            [MailFile {
                name: "invoice.pdf".to_owned(),
                mime_type: "application/pdf".to_owned(),
                bytes: b"%PDF-1.4".to_vec(),
            }]
        );
    }

    const VERIFIED: &str = "Authentication-Results: mx.google.com;\r\n       dkim=pass header.i=@example.com header.s=s1;\r\n       spf=pass (google.com: domain of partner@example.com designates 1.2.3.4 as permitted sender) smtp.mailfrom=partner@example.com;\r\n       dmarc=pass (p=NONE sp=NONE dis=NONE) header.from=example.com\r\n";

    fn with_headers(headers: &str) -> Vec<u8> {
        format!("{headers}From: partner@example.com\r\nTo: amason.project+sales@gmail.com\r\nSubject: Hi\r\n\r\nBody\r\n").into_bytes()
    }

    #[test]
    fn trusts_the_sender_when_gmail_verified_it() {
        assert!(parse(1, &with_headers(VERIFIED)).unwrap().authenticated);
    }

    #[test]
    fn does_not_trust_a_forged_or_unverified_sender() {
        // No verdict at all, as in a message from a server that does not add one.
        assert!(!parse(1, &with_headers("")).unwrap().authenticated);
        // Gmail's verdict says the checks failed.
        let failed = "Authentication-Results: mx.google.com; spf=softfail smtp.mailfrom=partner@example.com; dmarc=fail header.from=example.com\r\n";
        assert!(!parse(1, &with_headers(failed)).unwrap().authenticated);
        // The checks passed, but for another domain than the one in From.
        let other = "Authentication-Results: mx.google.com; dkim=pass header.i=@attacker.test; spf=pass smtp.mailfrom=x@attacker.test\r\n";
        assert!(!parse(1, &with_headers(other)).unwrap().authenticated);
        // A verdict written by someone else than Gmail, even on top.
        let fake = "Authentication-Results: evil.test; dmarc=pass header.from=example.com\r\n";
        assert!(!parse(1, &with_headers(fake)).unwrap().authenticated);
    }

    #[test]
    fn only_gmails_own_verdict_counts() {
        // A sender's own header below Gmail's does not override a failure.
        let headers = format!(
            "Authentication-Results: mx.google.com; dmarc=fail header.from=example.com\r\n{}",
            VERIFIED
        );
        assert!(!parse(1, &with_headers(&headers)).unwrap().authenticated);
    }

    #[test]
    fn summarises_which_checks_failed_without_addresses() {
        let failed = "Authentication-Results: mx.google.com;\r\n       dkim=pass header.i=@example-com.gappssmtp.com;\r\n       spf=softfail (google.com: domain of partner@example.com does not designate 1.2.3.4) smtp.mailfrom=partner@example.com;\r\n       dmarc=fail (p=NONE) header.from=example.com\r\n";
        let mail = parse(1, &with_headers(failed)).unwrap();
        assert!(!mail.authenticated);
        assert_eq!(
            mail.checks,
            "mx.google.com: dkim=pass spf=softfail dmarc=fail"
        );
        assert!(!mail.checks.contains('@'));
        assert_eq!(parse(1, &with_headers("")).unwrap().checks, "no verdict");
        // A sender-written header cannot flood the log.
        let long = format!(
            "Authentication-Results: evil.test; {}\r\n",
            "x=y; ".repeat(500)
        );
        let checks = parse(1, &with_headers(&long)).unwrap().checks;
        assert_eq!(checks.chars().count(), MAX_CHECKS_CHARS);
    }

    #[test]
    fn skips_a_message_without_sender() {
        assert!(parse(1, b"Subject: x\r\n\r\nbody").is_none());
    }

    fn inbox(host: &str, port: u16) -> ImapInbox {
        // In a workspace build another crate may enable a second crypto
        // provider of rustls, and then none is chosen on its own. This crate
        // only enables `ring`, and its constructor is the only way to name that
        // provider here: the deprecation points to `aws-lc-rs`, which this
        // crate does not link.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let _ = provider.install_default();
        ImapInbox::new(ImapConfig {
            host: host.into(),
            port,
            username: "amason.project@gmail.com".into(),
            password: "app-password-secret".into(),
            internal_domain: "amason.com".into(),
            public_domain: None,
            verifier: DEFAULT_VERIFIER.into(),
        })
    }

    #[test]
    fn a_message_that_keeps_failing_is_set_aside_after_the_limit() {
        let inbox = inbox("localhost", 993);
        for _ in 1..MAX_FAILURES {
            inbox.note_failure(7);
            assert!(!inbox.aside().contains(&7));
        }
        inbox.note_failure(7);
        assert!(inbox.aside().contains(&7));
        // Other messages are not affected, and the counter starts again.
        assert!(!inbox.aside().contains(&8));
        inbox.note_failure(7);
        assert!(inbox.failures.lock().unwrap().contains_key(&7));
    }

    #[test]
    fn set_aside_remembers_every_id() {
        let inbox = inbox("localhost", 993);
        inbox.set_aside(vec![1, 2, 3]);
        inbox.set_aside(vec![3, 4]);
        assert_eq!(inbox.aside().len(), 4);
    }

    #[tokio::test]
    async fn reading_and_marking_fail_cleanly_when_the_server_is_unreachable() {
        // Nothing listens on port 1.
        let inbox = inbox("127.0.0.1", 1);
        let error = inbox.fetch_unread().await.unwrap_err();
        assert!(error.0.starts_with("IMAP connection"), "{}", error.0);
        let error = inbox.mark_read(vec![1]).await.unwrap_err();
        assert!(error.0.starts_with("IMAP connection"), "{}", error.0);
        // The poller then falls back to its periodic check.
        let error = inbox
            .wait_for_mail(std::time::Duration::from_secs(1))
            .await
            .unwrap_err();
        assert!(error.0.starts_with("IMAP connection"), "{}", error.0);
        // The password never reaches the error that is logged.
        assert!(!error.0.contains("app-password-secret"));
    }

    #[tokio::test]
    async fn an_invalid_host_name_is_refused_before_connecting() {
        let error = inbox("not a host name", 993)
            .fetch_unread()
            .await
            .unwrap_err();
        assert!(error.0.starts_with("invalid IMAP host"), "{}", error.0);
    }

    #[tokio::test]
    async fn a_server_that_is_not_tls_fails_the_handshake() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = stream.write_all(b"* OK plain IMAP, no TLS\r\n").await;
        });
        // "localhost" is a valid TLS name; the answer is not a TLS handshake.
        let error = inbox("localhost", port).fetch_unread().await.unwrap_err();
        assert!(error.0.starts_with("IMAP TLS"), "{}", error.0);
    }

    #[test]
    fn a_message_without_subject_or_body_gets_placeholders() {
        let mail = parse(1, b"From: a@example.com\r\nTo: b@example.com\r\n\r\n").unwrap();
        assert_eq!(mail.subject, "(no subject)");
        assert_eq!(mail.body, "(empty message)");
    }

    #[test]
    fn long_subjects_and_bodies_are_cut() {
        let raw = format!(
            "From: a@example.com\r\nTo: b@example.com\r\nSubject: {}\r\n\r\n{}\r\n",
            "s".repeat(MAX_SUBJECT_CHARS + 50),
            "b".repeat(MAX_BODY_CHARS + 50)
        );
        let mail = parse(1, raw.as_bytes()).unwrap();
        assert_eq!(mail.subject.chars().count(), MAX_SUBJECT_CHARS);
        assert_eq!(mail.body.chars().count(), MAX_BODY_CHARS);
    }

    #[test]
    fn recipients_are_lowercased_from_to_cc_and_delivered_to() {
        let raw = b"From: A@Example.com\r\nTo: One@Example.com, Two@Example.com\r\nCc: Three@Example.com\r\nDelivered-To: Alias+Sales@Gmail.com\r\nSubject: x\r\n\r\nhi\r\n";
        let mail = parse(1, raw).unwrap();
        assert_eq!(mail.from, "a@example.com");
        for expected in [
            "one@example.com",
            "two@example.com",
            "three@example.com",
            "alias+sales@gmail.com",
        ] {
            assert!(mail.recipients.contains(&expected.to_owned()), "{expected}");
        }
    }

    #[test]
    fn an_attachment_without_a_name_is_called_attachment() {
        let raw = b"From: a@example.com\r\nTo: b@example.com\r\nSubject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nhi\r\n--b\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment\r\nContent-Transfer-Encoding: base64\r\n\r\nAQID\r\n--b--\r\n";
        let mail = parse(1, raw).unwrap();
        assert_eq!(mail.attachments.len(), 1);
        assert_eq!(mail.attachments[0].name, "attachment");
        assert_eq!(mail.attachments[0].bytes, [1, 2, 3]);
    }

    #[test]
    fn trusts_only_the_configured_verifier() {
        let own = "Authentication-Results: mail.amas0n.me;\r\n       dkim=pass header.d=example.com;\r\n       dmarc=pass header.from=example.com\r\n";
        let raw = with_headers(own);
        assert!(parse_with(1, &raw, "mail.amas0n.me").unwrap().authenticated);
        // The same verdict is worthless when another server is expected.
        assert!(!parse_with(1, &raw, "mx.google.com").unwrap().authenticated);
        assert!(!parse(1, &raw).unwrap().authenticated);
    }

    #[test]
    fn a_forged_verdict_written_by_the_sender_does_not_count() {
        // The server's own verdict is on top and says the checks failed. The
        // sender added a passing one with the same host name below it.
        let failed =
            "Authentication-Results: mail.amas0n.me; dmarc=fail header.from=example.com\r\n";
        let forged =
            "Authentication-Results: mail.amas0n.me; dmarc=pass header.from=example.com\r\n";
        let raw = with_headers(&format!("{failed}{forged}"));
        assert!(!parse_with(1, &raw, "mail.amas0n.me").unwrap().authenticated);
        // A forged verdict from another host name, even on top, does not count either.
        let other = "Authentication-Results: evil.test; dmarc=pass header.from=example.com\r\n";
        let raw = with_headers(&format!("{other}{failed}"));
        assert!(!parse_with(1, &raw, "mail.amas0n.me").unwrap().authenticated);
    }

    #[test]
    fn a_verdict_for_a_sender_without_a_domain_vouches_for_nobody() {
        assert!(!vouches_for(
            "mx.google.com; dmarc=pass header.from=example.com",
            "nobody"
        ));
        assert!(!vouches_for("", "a@example.com"));
        assert!(!vouches_for("mx.google.com", "a@example.com"));
    }

    #[test]
    fn comments_are_removed_with_nesting_and_unbalanced_parentheses() {
        assert_eq!(without_comments("a (b (c) d) e"), "a  e");
        assert_eq!(without_comments("a ) b"), "a  b");
    }
}
