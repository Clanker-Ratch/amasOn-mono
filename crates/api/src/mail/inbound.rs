//! Reception of external mail over IMAP (COM-04).
//!
//! The project's Gmail account receives the replies. Every message sent to
//! `<account>+<mailbox>@<domain>` is delivered to the internal mailbox
//! `<mailbox>@<corporate domain>`. Reading goes through [`Inbox`] so tests use
//! a fake; delivery goes through [`MailSink`] so the routing can be tested
//! without a database.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

/// A message found in the account's inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundMail {
    /// Identifies the message to the inbox, to mark it read. The IMAP UID.
    pub id: u32,
    /// Address that sent it.
    pub from: String,
    /// Every address in `To`, `Cc` and `Delivered-To`: the `+` part may be in any.
    pub recipients: Vec<String>,
    pub subject: String,
    pub body: String,
    /// Whether the receiving server vouched for `from` (DMARC, or SPF or DKIM
    /// aligned with its domain). `From` alone is trivially forged, so mail
    /// that is not authenticated is never delivered under a user's name.
    pub authenticated: bool,
}

#[derive(Debug)]
pub struct InboxError(pub String);

pub type InboxFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, InboxError>> + Send + 'a>>;

/// The account's inbox. A message stays unread until `mark_read`, which is
/// what makes it be read only once, even after a restart of the API.
pub trait Inbox: Send + Sync + 'static {
    fn fetch_unread(&self) -> InboxFuture<'_, Vec<InboundMail>>;
    fn mark_read(&self, ids: Vec<u32>) -> InboxFuture<'_, ()>;
    /// Messages left unread on purpose (unknown senders). Later fetches skip
    /// them, so they cannot fill every batch and stop new mail from arriving.
    fn set_aside(&self, ids: Vec<u32>);
    /// A delivery of this message failed. After a few failures in a row the
    /// inbox sets it aside, so a message that always fails cannot stall it.
    fn note_failure(&self, id: u32);
}

/// Failed deliveries of one message before the inbox sets it aside.
pub const MAX_FAILURES: u8 = 3;

/// What happened to a message handed to the sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Delivered,
    /// No active employee has that mailbox. Nobody can ever read the message.
    UnknownMailbox,
    /// The sender is not a registered user. How to treat these is pending PO
    /// approval in the specification, so the message stays unread.
    UnknownSender,
}

pub type SinkFuture<'a> = Pin<Box<dyn Future<Output = Result<Delivery, String>> + Send + 'a>>;

/// Where messages go once routed: the internal mail service.
pub trait MailSink: Send + Sync + 'static {
    fn deliver<'a>(&'a self, mailbox: &'a str, mail: &'a InboundMail) -> SinkFuture<'a>;
}

/// The mailbox named by the `+` part of the first address that has one for
/// this account. Gmail ignores case and dots in the part before the `+`, so
/// the comparison does too.
pub fn mailbox_for(account: &str, recipients: &[String]) -> Option<String> {
    let (account_local, account_domain) = account.rsplit_once('@')?;
    let base = normalize_local(account_local);
    let domain = canonical_domain(account_domain);
    recipients.iter().find_map(|address| {
        let (local, address_domain) = address.rsplit_once('@')?;
        let (address_base, tag) = local.split_once('+')?;
        let matches =
            normalize_local(address_base) == base && canonical_domain(address_domain) == domain;
        let tag = tag.trim().to_lowercase();
        (matches && !tag.is_empty()).then_some(tag)
    })
}

fn normalize_local(local: &str) -> String {
    local.replace('.', "").to_lowercase()
}

/// `googlemail.com` and `gmail.com` are the same account.
fn canonical_domain(domain: &str) -> String {
    let domain = domain.trim().to_lowercase();
    if domain == "googlemail.com" {
        "gmail.com".to_owned()
    } else {
        domain
    }
}

/// What one pass over the inbox did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PollReport {
    pub delivered: usize,
    /// Marked read without being delivered (no `+` part or unknown mailbox).
    pub discarded: usize,
    /// Left unread for a later version.
    pub pending: usize,
}

/// Reads the unread messages once and delivers them. A message is marked
/// read only after it was delivered or judged undeliverable, so a failure
/// leaves it for the next pass.
pub async fn poll_once(
    inbox: &dyn Inbox,
    sink: &dyn MailSink,
    account: &str,
) -> Result<PollReport, InboxError> {
    let mut report = PollReport::default();
    let mut done = Vec::new();
    let mut aside = Vec::new();
    for mail in inbox.fetch_unread().await? {
        if !mail.authenticated {
            // Treated like an unknown sender: kept unread, out of later batches.
            eprintln!("incoming mail from an unauthenticated sender left unread");
            report.pending += 1;
            aside.push(mail.id);
            continue;
        }
        let Some(mailbox) = mailbox_for(account, &mail.recipients) else {
            // Mail for the account itself, such as Google notices.
            report.discarded += 1;
            done.push(mail.id);
            continue;
        };
        match sink.deliver(&mailbox, &mail).await {
            Ok(Delivery::Delivered) => {
                report.delivered += 1;
                done.push(mail.id);
            }
            Ok(Delivery::UnknownMailbox) => {
                eprintln!("incoming mail for unknown mailbox {mailbox}");
                report.discarded += 1;
                done.push(mail.id);
            }
            Ok(Delivery::UnknownSender) => {
                report.pending += 1;
                aside.push(mail.id);
            }
            Err(error) => {
                eprintln!("incoming mail not delivered: {error}");
                inbox.note_failure(mail.id);
            }
        }
    }
    if !aside.is_empty() {
        inbox.set_aside(aside);
    }
    if !done.is_empty() {
        // The messages are already delivered: if Gmail cannot flag them now,
        // skipping them in later passes keeps them from arriving twice.
        if let Err(error) = inbox.mark_read(done.clone()).await {
            eprintln!("incoming mail not marked read: {}", error.0);
            inbox.set_aside(done);
        }
    }
    Ok(report)
}

/// Checks the inbox every minute for as long as the API runs.
pub fn spawn_poller(
    inbox: Arc<dyn Inbox>,
    sink: Arc<dyn MailSink>,
    account: String,
    every: Duration,
) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(every);
        // A slow pass must not be followed by a burst of catch-up passes.
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            if let Err(error) = poll_once(inbox.as_ref(), sink.as_ref(), &account).await {
                eprintln!("incoming mail check failed: {}", error.0);
            }
        }
    });
}

fn non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Settings of the IMAP reader, read from the environment.
#[derive(Debug, Clone)]
pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    /// The Gmail address: user name and base of the `+` addresses.
    pub username: String,
    pub password: String,
    /// Domain of the internal mailboxes (`sales@<domain>`).
    pub internal_domain: String,
}

impl ImapConfig {
    /// `Ok(None)` when `MAIL_IMAP_HOST` is unset: the reader is then off.
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let Some(host) = non_empty("MAIL_IMAP_HOST") else {
            return Ok(None);
        };
        let port = match non_empty("MAIL_IMAP_PORT") {
            Some(port) => port
                .parse()
                .map_err(|_| "MAIL_IMAP_PORT must be a port number")?,
            None => 993,
        };
        Ok(Some(Self {
            host,
            port,
            username: non_empty("MAIL_IMAP_USERNAME")
                .ok_or("MAIL_IMAP_USERNAME must be set when MAIL_IMAP_HOST is")?,
            password: non_empty("MAIL_IMAP_PASSWORD")
                .ok_or("MAIL_IMAP_PASSWORD must be set when MAIL_IMAP_HOST is")?,
            internal_domain: non_empty("MAIL_INTERNAL_DOMAIN")
                .unwrap_or_else(|| "amason.com".to_owned())
                .to_lowercase(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const ACCOUNT: &str = "amason.project@gmail.com";

    fn mail(id: u32, to: &[&str]) -> InboundMail {
        InboundMail {
            id,
            from: "partner@example.com".to_owned(),
            recipients: to.iter().map(|to| (*to).to_owned()).collect(),
            subject: "Re: Offer".to_owned(),
            body: "Thanks".to_owned(),
            authenticated: true,
        }
    }

    fn recipients(to: &[&str]) -> Vec<String> {
        to.iter().map(|to| (*to).to_owned()).collect()
    }

    #[test]
    fn routes_by_the_plus_part() {
        assert_eq!(
            mailbox_for(ACCOUNT, &recipients(&["amason.project+sales@gmail.com"])).as_deref(),
            Some("sales")
        );
    }

    #[test]
    fn ignores_case_and_dots_like_gmail_does() {
        let to = recipients(&["AmasonProject+Logistics@Googlemail.com"]);
        assert_eq!(mailbox_for(ACCOUNT, &to).as_deref(), Some("logistics"));
    }

    #[test]
    fn finds_the_alias_among_other_recipients() {
        let to = recipients(&["someone@example.com", "amason.project+sales@gmail.com"]);
        assert_eq!(mailbox_for(ACCOUNT, &to).as_deref(), Some("sales"));
    }

    #[test]
    fn no_mailbox_without_a_plus_part_or_for_another_account() {
        assert_eq!(mailbox_for(ACCOUNT, &recipients(&[ACCOUNT])), None);
        assert_eq!(
            mailbox_for(ACCOUNT, &recipients(&["amason.project+@gmail.com"])),
            None
        );
        assert_eq!(
            mailbox_for(ACCOUNT, &recipients(&["other+sales@gmail.com"])),
            None
        );
        assert_eq!(
            mailbox_for(ACCOUNT, &recipients(&["amason.project+sales@example.com"])),
            None
        );
    }

    /// An inbox that, like Gmail, only returns what was not marked read.
    #[derive(Default)]
    struct FakeInbox {
        unread: Mutex<Vec<InboundMail>>,
        aside: Mutex<Vec<u32>>,
        failures: Mutex<Vec<u32>>,
        /// Gmail refuses to flag messages as read.
        flags_fail: bool,
    }

    impl FakeInbox {
        fn with(unread: Vec<InboundMail>) -> Self {
            Self {
                unread: Mutex::new(unread),
                ..Self::default()
            }
        }
    }

    impl Inbox for FakeInbox {
        /// Like the IMAP inbox: at most three per batch, skipping those set aside.
        fn fetch_unread(&self) -> InboxFuture<'_, Vec<InboundMail>> {
            Box::pin(async move {
                let aside = self.aside.lock().unwrap().clone();
                Ok(self
                    .unread
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|mail| !aside.contains(&mail.id))
                    .take(3)
                    .cloned()
                    .collect())
            })
        }

        fn set_aside(&self, ids: Vec<u32>) {
            self.aside.lock().unwrap().extend(ids);
        }

        fn note_failure(&self, id: u32) {
            let mut failures = self.failures.lock().unwrap();
            failures.push(id);
            if failures.iter().filter(|failed| **failed == id).count() >= usize::from(MAX_FAILURES)
            {
                self.aside.lock().unwrap().push(id);
            }
        }

        fn mark_read(&self, ids: Vec<u32>) -> InboxFuture<'_, ()> {
            Box::pin(async move {
                if self.flags_fail {
                    return Err(InboxError("flags refused".to_owned()));
                }
                self.unread
                    .lock()
                    .unwrap()
                    .retain(|mail| !ids.contains(&mail.id));
                Ok(())
            })
        }
    }

    /// Delivers to the mailboxes it knows and records what it received.
    #[derive(Default)]
    struct FakeSink {
        delivered: Mutex<Vec<(String, u32)>>,
    }

    impl MailSink for FakeSink {
        fn deliver<'a>(&'a self, mailbox: &'a str, mail: &'a InboundMail) -> SinkFuture<'a> {
            Box::pin(async move {
                if mail.from == "stranger@example.com" {
                    return Ok(Delivery::UnknownSender);
                }
                if mail.from == "broken@example.com" {
                    return Err("database down".to_owned());
                }
                if !["sales", "logistics"].contains(&mailbox) {
                    return Ok(Delivery::UnknownMailbox);
                }
                self.delivered
                    .lock()
                    .unwrap()
                    .push((mailbox.to_owned(), mail.id));
                Ok(Delivery::Delivered)
            })
        }
    }

    #[tokio::test]
    async fn delivers_each_message_to_the_mailbox_in_its_plus_part() {
        let inbox = FakeInbox::with(vec![
            mail(1, &["amason.project+sales@gmail.com"]),
            mail(2, &["amason.project+logistics@gmail.com"]),
        ]);
        let sink = FakeSink::default();
        let report = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        assert_eq!(report.delivered, 2);
        assert_eq!(
            *sink.delivered.lock().unwrap(),
            [("sales".to_owned(), 1), ("logistics".to_owned(), 2)]
        );
    }

    #[tokio::test]
    async fn a_message_is_not_delivered_twice() {
        let inbox = FakeInbox::with(vec![mail(1, &["amason.project+sales@gmail.com"])]);
        let sink = FakeSink::default();
        poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        let second = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        assert_eq!(second, PollReport::default());
        assert_eq!(sink.delivered.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn undeliverable_mail_is_marked_read_but_unknown_senders_wait() {
        let mut stranger = mail(3, &["amason.project+sales@gmail.com"]);
        stranger.from = "stranger@example.com".to_owned();
        let inbox = FakeInbox::with(vec![
            mail(1, &[ACCOUNT]),
            mail(2, &["amason.project+nobody@gmail.com"]),
            stranger,
        ]);
        let report = poll_once(&inbox, &FakeSink::default(), ACCOUNT)
            .await
            .unwrap();
        assert_eq!(
            report,
            PollReport {
                delivered: 0,
                discarded: 2,
                pending: 1
            }
        );
        let left: Vec<u32> = inbox.unread.lock().unwrap().iter().map(|m| m.id).collect();
        assert_eq!(left, [3]);
    }

    #[tokio::test]
    async fn unknown_senders_do_not_block_new_mail() {
        let stranger = |id| {
            let mut mail = mail(id, &["amason.project+sales@gmail.com"]);
            mail.from = "stranger@example.com".to_owned();
            mail
        };
        let inbox = FakeInbox::with(vec![
            stranger(1),
            stranger(2),
            stranger(3),
            mail(4, &["amason.project+sales@gmail.com"]),
        ]);
        let sink = FakeSink::default();
        // The first batch is full of unknown senders; the next one still
        // reaches the message behind them.
        poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        let second = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        assert_eq!(second.delivered, 1);
        assert_eq!(*sink.delivered.lock().unwrap(), [("sales".to_owned(), 4)]);
    }

    #[tokio::test]
    async fn unauthenticated_mail_is_never_delivered() {
        let mut forged = mail(1, &["amason.project+sales@gmail.com"]);
        forged.authenticated = false;
        let inbox = FakeInbox::with(vec![forged]);
        let sink = FakeSink::default();

        let report = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();

        assert_eq!(report.pending, 1);
        assert!(sink.delivered.lock().unwrap().is_empty());
        // Left unread, and out of later batches.
        assert_eq!(inbox.unread.lock().unwrap().len(), 1);
        assert_eq!(*inbox.aside.lock().unwrap(), [1]);
    }

    #[tokio::test]
    async fn a_failed_read_flag_does_not_deliver_twice() {
        let inbox = FakeInbox {
            flags_fail: true,
            ..FakeInbox::with(vec![mail(1, &["amason.project+sales@gmail.com"])])
        };
        let sink = FakeSink::default();

        poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        poll_once(&inbox, &sink, ACCOUNT).await.unwrap();

        assert_eq!(sink.delivered.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_message_that_keeps_failing_is_set_aside() {
        let broken = |id| {
            let mut mail = mail(id, &["amason.project+sales@gmail.com"]);
            mail.from = "broken@example.com".to_owned();
            mail
        };
        let inbox = FakeInbox::with(vec![
            broken(1),
            broken(2),
            broken(3),
            mail(4, &["amason.project+sales@gmail.com"]),
        ]);
        let sink = FakeSink::default();

        for _ in 0..MAX_FAILURES {
            poll_once(&inbox, &sink, ACCOUNT).await.unwrap();
        }
        assert!(sink.delivered.lock().unwrap().is_empty());
        let next = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();

        assert_eq!(next.delivered, 1);
        assert_eq!(*sink.delivered.lock().unwrap(), [("sales".to_owned(), 4)]);
    }
}
