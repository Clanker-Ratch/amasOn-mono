//! Reception of external mail over IMAP (COM-04).
//!
//! With Gmail, the project's account receives the replies and every message
//! sent to `<account>+<mailbox>@<domain>` is delivered to the internal mailbox
//! `<mailbox>@<corporate domain>`. With the own mail server, every address of
//! the public domain lands in the account (catch-all) and
//! `<mailbox>@<public domain>` is delivered to `<mailbox>@<corporate domain>`. Reading goes through [`Inbox`] so tests use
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
    /// Every attached file as it came. The API applies the limits of COM-09.
    pub attachments: Vec<crate::MailFile>,
    /// Whether the receiving server vouched for `from` (DMARC, or SPF or DKIM
    /// aligned with its domain). `From` alone is trivially forged, so mail
    /// that is not authenticated is still delivered, but never under a
    /// registered user's name.
    pub authenticated: bool,
    /// The receiving server's checks and their results, for the log
    /// (`mx.google.com: spf=pass dmarc=fail`). Never holds an address.
    pub checks: String,
}

#[derive(Debug)]
pub struct InboxError(pub String);

pub type InboxFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, InboxError>> + Send + 'a>>;

/// The account's inbox. A message stays unread until `mark_read`, which is
/// what makes it be read only once, even after a restart of the API.
pub trait Inbox: Send + Sync + 'static {
    fn fetch_unread(&self) -> InboxFuture<'_, Vec<InboundMail>>;
    fn mark_read(&self, ids: Vec<u32>) -> InboxFuture<'_, ()>;
    /// Messages left unread on purpose (already delivered but not flagged
    /// read). Later fetches skip them, so they are not delivered twice.
    fn set_aside(&self, ids: Vec<u32>);
    /// A delivery of this message failed. After a few failures in a row the
    /// inbox sets it aside, so a message that always fails cannot stall it.
    fn note_failure(&self, id: u32);
    /// Returns when new mail may have arrived, or after `max` at the latest.
    /// The default just waits: a plain periodic check.
    fn wait_for_mail(&self, max: Duration) -> InboxFuture<'_, ()> {
        Box::pin(async move {
            tokio::time::sleep(max).await;
            Ok(())
        })
    }
}

/// Failed deliveries of one message before the inbox sets it aside.
pub const MAX_FAILURES: u8 = 3;

/// What happened to a message handed to the sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Delivered,
    /// No active employee has that mailbox. Nobody can ever read the message.
    UnknownMailbox,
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
    mailbox_for_with(account, None, recipients)
}

/// With the own mail server (`public_domain`), the local part of the first
/// address of that domain that is not the account itself (a `+` part is
/// ignored). Without it, [`mailbox_for`]'s `+` routing.
pub fn mailbox_for_with(
    account: &str,
    public_domain: Option<&str>,
    recipients: &[String],
) -> Option<String> {
    if let Some(public_domain) = public_domain {
        let account = account.trim().to_lowercase();
        return recipients.iter().find_map(|address| {
            let address = address.trim().to_lowercase();
            let (local, domain) = address.rsplit_once('@')?;
            let local = local.split_once('+').map_or(local, |(base, _)| base);
            let own = format!("{local}@{domain}");
            (domain == public_domain && !local.is_empty() && own != account)
                .then(|| local.to_owned())
        });
    }
    plus_mailbox(account, recipients)
}

fn plus_mailbox(account: &str, recipients: &[String]) -> Option<String> {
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
}

/// Reads the unread messages once and delivers them. A message is marked
/// read only after it was delivered or judged undeliverable, so a failure
/// leaves it for the next pass.
pub async fn poll_once(
    inbox: &dyn Inbox,
    sink: &dyn MailSink,
    account: &str,
) -> Result<PollReport, InboxError> {
    poll_once_with(inbox, sink, account, None).await
}

/// [`poll_once`] with the routing of the own mail server (see
/// [`mailbox_for_with`]).
pub async fn poll_once_with(
    inbox: &dyn Inbox,
    sink: &dyn MailSink,
    account: &str,
    public_domain: Option<&str>,
) -> Result<PollReport, InboxError> {
    let mut report = PollReport::default();
    let mut done = Vec::new();
    // Mail Gmail did not authenticate is delivered too (issue 197): the sink
    // decides whose name it carries.
    for mail in inbox.fetch_unread().await? {
        let Some(mailbox) = mailbox_for_with(account, public_domain, &mail.recipients) else {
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
            Err(error) => {
                eprintln!("incoming mail not delivered: {error}");
                inbox.note_failure(mail.id);
            }
        }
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

/// Delivers incoming mail for as long as the API runs: a pass, then a wait
/// until the inbox reports new mail (IMAP IDLE) or `every` has passed, so a
/// lost notification costs at most `every`.
pub fn spawn_poller(
    inbox: Arc<dyn Inbox>,
    sink: Arc<dyn MailSink>,
    account: String,
    public_domain: Option<String>,
    every: Duration,
) {
    tokio::spawn(async move {
        loop {
            let started = tokio::time::Instant::now();
            if let Err(error) = poll_once_with(
                inbox.as_ref(),
                sink.as_ref(),
                &account,
                public_domain.as_deref(),
            )
            .await
            {
                eprintln!("incoming mail check failed: {}", error.0);
            }
            if let Err(error) = inbox.wait_for_mail(every).await {
                // No IDLE this time: fall back to the periodic check.
                eprintln!("incoming mail wait failed: {}", error.0);
                tokio::time::sleep(every).await;
            }
            // A server that keeps waking the reader must not make it spin.
            tokio::time::sleep_until(started + MIN_PASS_INTERVAL).await;
        }
    });
}

/// Shortest time between two passes over the inbox.
const MIN_PASS_INTERVAL: Duration = Duration::from_secs(2);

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
    /// Domain of the public addresses on the own mail server (`amas0n.me`):
    /// `<mailbox>@<public domain>` goes to `<mailbox>@<internal domain>`.
    /// Without it, the `+` routing of Gmail.
    pub public_domain: Option<String>,
    /// Host name that writes the `Authentication-Results` verdict the API
    /// trusts: `mx.google.com` for Gmail, the mail server's own host name
    /// otherwise.
    pub verifier: String,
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
            public_domain: non_empty("MAIL_PUBLIC_DOMAIN").map(|domain| domain.to_lowercase()),
            verifier: non_empty("MAIL_VERIFIER")
                .unwrap_or_else(|| crate::imap::DEFAULT_VERIFIER.to_owned())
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
            attachments: Vec::new(),
            authenticated: true,
            checks: "mx.google.com: dmarc=pass".to_owned(),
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

    const PUBLIC: Option<&str> = Some("amas0n.me");
    const OWN_ACCOUNT: &str = "amason@amas0n.me";

    #[test]
    fn with_the_own_server_the_local_part_of_the_public_domain_is_the_mailbox() {
        let to = recipients(&["partner@example.com", "Logistica@Amas0n.me"]);
        assert_eq!(
            mailbox_for_with(OWN_ACCOUNT, PUBLIC, &to).as_deref(),
            Some("logistica")
        );
        // A + part is not part of the mailbox.
        let to = recipients(&["juan+offers@amas0n.me"]);
        assert_eq!(
            mailbox_for_with(OWN_ACCOUNT, PUBLIC, &to).as_deref(),
            Some("juan")
        );
    }

    #[tokio::test]
    async fn with_the_own_server_a_pass_delivers_by_public_address() {
        let inbox = FakeInbox::with(vec![
            mail(1, &["logistics@amas0n.me"]),
            mail(2, &["nobody@amas0n.me"]),
            mail(3, &[OWN_ACCOUNT]),
        ]);
        let sink = FakeSink::default();
        let report = poll_once_with(&inbox, &sink, OWN_ACCOUNT, PUBLIC)
            .await
            .unwrap();
        assert_eq!(
            report,
            PollReport {
                delivered: 1,
                discarded: 2
            }
        );
        assert_eq!(
            *sink.delivered.lock().unwrap(),
            vec![("logistics".to_owned(), 1)]
        );
    }

    #[test]
    fn with_the_own_server_other_domains_and_the_account_are_not_mailboxes() {
        assert_eq!(
            mailbox_for_with(OWN_ACCOUNT, PUBLIC, &recipients(&[OWN_ACCOUNT])),
            None
        );
        assert_eq!(
            mailbox_for_with(OWN_ACCOUNT, PUBLIC, &recipients(&["sales@dev.amas0n.me"])),
            None
        );
        assert_eq!(
            mailbox_for_with(OWN_ACCOUNT, PUBLIC, &recipients(&["@amas0n.me"])),
            None
        );
        // Gmail's + routing does not apply on the own server.
        assert_eq!(
            mailbox_for_with(
                OWN_ACCOUNT,
                PUBLIC,
                &recipients(&["amason+sales@gmail.com"])
            ),
            None
        );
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
    async fn undeliverable_mail_is_marked_read() {
        let inbox = FakeInbox::with(vec![
            mail(1, &[ACCOUNT]),
            mail(2, &["amason.project+nobody@gmail.com"]),
        ]);
        let report = poll_once(&inbox, &FakeSink::default(), ACCOUNT)
            .await
            .unwrap();
        assert_eq!(
            report,
            PollReport {
                delivered: 0,
                discarded: 2,
            }
        );
        assert!(inbox.unread.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unauthenticated_mail_is_delivered_too() {
        // A Google Workspace sender whose domain Gmail could not vouch for.
        let mut stranger = mail(1, &["amason.project+sales@gmail.com"]);
        stranger.authenticated = false;
        let inbox = FakeInbox::with(vec![stranger]);
        let sink = FakeSink::default();

        let report = poll_once(&inbox, &sink, ACCOUNT).await.unwrap();

        assert_eq!(report.delivered, 1);
        assert_eq!(*sink.delivered.lock().unwrap(), [("sales".to_owned(), 1)]);
        assert!(inbox.unread.lock().unwrap().is_empty());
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
