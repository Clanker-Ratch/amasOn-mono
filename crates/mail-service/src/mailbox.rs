//! Every employee's own mailbox on the mail server (PO, December 21, 2026).
//!
//! Mail is not kept in the database: each employee has an account
//! `<name>@<public domain>` on Stalwart, and the API reads and writes it as
//! that employee. It sends over SMTP submission, keeps a copy in Sent over
//! IMAP, and reads both folders over IMAP. The read state is the IMAP
//! `\Seen` flag and the files travel inside the message.
//!
//! The account's password is the employee's own login password (the same
//! Argon2 hash as in the database, kept in step by the API), so they also use
//! it from a mail client. The API never knows that password: it opens the
//! mailbox with an app password of its own, which it gets from the server and
//! keeps only in memory. The environment's own account creates the accounts
//! and sets their password (ADR 0011).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use domain::mail::{Folder, MAX_BODY_CHARS, MAX_SUBJECT_CHARS};
use futures_util::TryStreamExt;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use mail_parser::{MessageParser, MimeHeaders};
use serde_json::{Value, json};

use crate::MailFile;
use crate::imap::{addresses, connect, vouches_for_with};
use crate::transport::with_content;

/// Folder that keeps what an employee sent. Stalwart creates it with every
/// account (special use `\Sent`).
pub const SENT_FOLDER: &str = "Sent Items";

/// Why the mail server could not do what was asked. The detail is for the
/// log only: it never holds a password.
#[derive(Debug)]
pub struct MailboxError(pub String);

pub type MailboxFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, MailboxError>> + Send + 'a>>;

/// Who vouches for the sender of a message in a mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Sent from an account of the server: it carries no
    /// `Authentication-Results`, because only mail from outside is checked,
    /// and the server lets an account send only from its own address.
    Local,
    /// From outside, and the server verified its `From` (DMARC, or SPF or DKIM
    /// aligned with its domain).
    Authenticated,
    /// From outside, and nothing proves who sent it.
    NotAuthenticated,
}

/// A message as it is in a mailbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMail {
    /// The folder in the high 32 bits and the IMAP UID in the low ones, so the
    /// same number never names two messages of one mailbox.
    pub id: u64,
    pub from: String,
    /// Every address in `To` and `Cc`.
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    /// Seconds since 1970 (UTC): the `Date` header, or when the server got it.
    pub sent_at: i64,
    /// `Some` only in the inbox: in Sent there is nothing to read.
    pub seen: Option<bool>,
    pub verdict: Verdict,
    /// Empty in a list: only one message is read whole.
    pub attachments: Vec<MailFile>,
}

/// A message an employee sends. The addresses are already the ones of the
/// mail server for employees, or a collaborator's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMail {
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<MailFile>,
}

/// The employees' mailboxes. `mailbox` is always the employee's address on
/// the server (`ana@amas0n.me`).
pub trait Mailboxes: Send + Sync + 'static {
    /// Creates the account if it does not exist yet. Every other call
    /// expects it to exist.
    fn ensure(&self, mailbox: &str) -> MailboxFuture<'_, ()>;
    /// Gives the mailbox the employee's login password, as its Argon2 hash
    /// (PHC string), creating the mailbox if needed. `None`, for an account
    /// that may no longer log in, leaves it a random password nobody knows;
    /// a mailbox that does not exist is then left alone. The API keeps
    /// opening the mailbox either way.
    fn set_password(&self, mailbox: &str, hash: Option<String>) -> MailboxFuture<'_, ()>;
    /// Sends and keeps a copy in Sent. Returns the id of that copy.
    fn send(&self, mailbox: &str, mail: NewMail) -> MailboxFuture<'_, u64>;
    /// The messages of a folder, newest first.
    fn list(&self, mailbox: &str, folder: Folder) -> MailboxFuture<'_, Vec<StoredMail>>;
    /// One message with its files, or `None` if the mailbox has no such id.
    fn get(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, Option<StoredMail>>;
    /// Marks a message of the inbox read or unread. `false` if there is none.
    fn set_seen(&self, mailbox: &str, id: u64, seen: bool) -> MailboxFuture<'_, bool>;
    /// Deletes a message of the inbox or Sent for good. `false` if there is
    /// none, so another mailbox's id never deletes anything.
    fn delete(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, bool>;
}

/// How the employees' addresses on the server relate to those in the
/// database: `ana@amason.com` is `ana@amas0n.me`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addresses {
    /// Domain of the addresses in the database (`amason.com`).
    pub internal_domain: String,
    /// Domain of the mail server for this environment (`amas0n.me`).
    pub public_domain: String,
}

impl Addresses {
    /// The mailbox of an address in the internal domain, or `None` for any other.
    pub fn mailbox(&self, corporate: &str) -> Option<String> {
        let (local, domain) = corporate.trim().rsplit_once('@')?;
        (domain.eq_ignore_ascii_case(&self.internal_domain) && !local.is_empty())
            .then(|| format!("{}@{}", local.to_lowercase(), self.public_domain))
    }

    /// The address as the database knows it: a mailbox of the public domain
    /// becomes its internal address, any other is kept.
    pub fn corporate(&self, address: &str) -> String {
        let address = address.trim().to_lowercase();
        match address.rsplit_once('@') {
            Some((local, domain)) if domain == self.public_domain && !local.is_empty() => {
                format!("{local}@{}", self.internal_domain)
            }
            _ => address,
        }
    }

    /// Whether an address uses either of the two domains.
    pub fn is_own(&self, address: &str) -> bool {
        address.rsplit_once('@').is_some_and(|(_, domain)| {
            domain.eq_ignore_ascii_case(&self.internal_domain)
                || domain.eq_ignore_ascii_case(&self.public_domain)
        })
    }
}

/// Settings of the mailboxes, read from the environment.
#[derive(Clone)]
pub struct MailboxConfig {
    /// The server's host name, for IMAP, SMTP and its HTTPS API.
    pub host: String,
    pub imap_port: u16,
    pub smtp_port: u16,
    /// Base URL of the server's JMAP API (`https://mail.amas0n.me`).
    pub admin_url: String,
    /// The environment's own account, which creates the employees' ones.
    pub account: String,
    pub account_password: String,
    pub addresses: Addresses,
    /// Host name that writes the `Authentication-Results` the API trusts.
    pub verifier: String,
}

impl std::fmt::Debug for MailboxConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailboxConfig")
            .field("host", &self.host)
            .field("admin_url", &self.admin_url)
            .field("account", &self.account)
            .field("addresses", &self.addresses)
            .finish_non_exhaustive()
    }
}

impl MailboxConfig {
    /// `Ok(None)` when `MAIL_ADMIN_URL` is unset: the environment has no
    /// mail server of its own, and internal mail answers 503.
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let Some(admin_url) = non_empty("MAIL_ADMIN_URL") else {
            return Ok(None);
        };
        let required = |name: &'static str, message: &'static str| non_empty(name).ok_or(message);
        let port = |name: &'static str, default: u16, message: &'static str| match non_empty(name) {
            Some(port) => port.parse().map_err(|_| message),
            None => Ok(default),
        };
        Ok(Some(Self {
            host: required(
                "MAIL_IMAP_HOST",
                "MAIL_IMAP_HOST must be set with MAIL_ADMIN_URL",
            )?,
            imap_port: port(
                "MAIL_IMAP_PORT",
                993,
                "MAIL_IMAP_PORT must be a port number",
            )?,
            smtp_port: port(
                "MAIL_SUBMISSION_PORT",
                587,
                "MAIL_SUBMISSION_PORT must be a port number",
            )?,
            admin_url: admin_url.trim_end_matches('/').to_owned(),
            account: required(
                "MAIL_IMAP_USERNAME",
                "MAIL_IMAP_USERNAME must be set with MAIL_ADMIN_URL",
            )?,
            account_password: required(
                "MAIL_IMAP_PASSWORD",
                "MAIL_IMAP_PASSWORD must be set with MAIL_ADMIN_URL",
            )?,
            addresses: Addresses {
                internal_domain: non_empty("MAIL_INTERNAL_DOMAIN")
                    .unwrap_or_else(|| "amason.com".to_owned())
                    .to_lowercase(),
                public_domain: required(
                    "MAIL_PUBLIC_DOMAIN",
                    "MAIL_PUBLIC_DOMAIN must be set with MAIL_ADMIN_URL",
                )?
                .to_lowercase(),
            },
            verifier: non_empty("MAIL_VERIFIER")
                .unwrap_or_else(|| crate::imap::DEFAULT_VERIFIER.to_owned())
                .to_lowercase(),
        }))
    }
}

fn non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn message_id(folder: Folder, uid: u32) -> u64 {
    let folder = match folder {
        Folder::Inbox => 0,
        Folder::Sent => 1,
    };
    (folder << 32) | u64::from(uid)
}

fn split_id(id: u64) -> Option<(Folder, u32)> {
    let folder = match id >> 32 {
        0 => Folder::Inbox,
        1 => Folder::Sent,
        _ => return None,
    };
    let uid = (id & 0xFFFF_FFFF) as u32;
    (uid != 0).then_some((folder, uid))
}

fn folder_name(folder: Folder) -> &'static str {
    match folder {
        Folder::Inbox => "INBOX",
        Folder::Sent => SENT_FOLDER,
    }
}

/// Turns a raw message (whole or only its headers) into a [`StoredMail`].
pub fn read_mail(
    id: u64,
    raw: &[u8],
    seen: Option<bool>,
    received_at: Option<i64>,
    verifier: &str,
) -> Option<StoredMail> {
    let message = MessageParser::default().parse(raw)?;
    let from = addresses(message.from())
        .into_iter()
        .next()
        .unwrap_or_default();
    let mut to = addresses(message.to());
    to.extend(addresses(message.cc()));
    let subject = message.subject().unwrap_or("").trim();
    let subject = if subject.is_empty() {
        "(no subject)"
    } else {
        subject
    };
    // The server writes its verdict on top of every message from outside;
    // mail sent from one of its accounts has none (see `Verdict::Local`).
    let verdict = match message
        .header_values("Authentication-Results")
        .next()
        .and_then(|value| value.as_text())
    {
        None => Verdict::Local,
        Some(verdict) if vouches_for_with(verdict, &from, verifier) => Verdict::Authenticated,
        Some(_) => Verdict::NotAuthenticated,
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
    Some(StoredMail {
        id,
        from,
        to,
        subject: subject.chars().take(MAX_SUBJECT_CHARS).collect(),
        body: body.trim_end().chars().take(MAX_BODY_CHARS).collect(),
        sent_at: message
            .date()
            .map(|date| date.to_timestamp())
            .or(received_at)
            .unwrap_or_default(),
        seen,
        verdict,
        attachments,
    })
}

/// Description of the app password the API opens each mailbox with.
const API_PASSWORD_DESCRIPTION: &str = "amasOn API";

/// The mailboxes on Stalwart.
pub struct StalwartMailboxes {
    config: MailboxConfig,
    http: reqwest::Client,
    /// Mailboxes known to exist, so the server is asked once per mailbox.
    known: Mutex<HashSet<String>>,
    /// What the API knows of each mailbox's passwords. One lock for all, held
    /// across the server calls that change a password: a new app password
    /// briefly swaps the main one (see [`StalwartMailboxes::api_password`]).
    passwords: tokio::sync::Mutex<Passwords>,
}

#[derive(Default)]
struct Passwords {
    /// The API's app password of each mailbox. Lost on restart: a new one is
    /// made then, and the old one destroyed.
    api: HashMap<String, String>,
    /// The login hash each mailbox was last given (`None`: no password).
    login: HashMap<String, Option<String>>,
}

impl StalwartMailboxes {
    pub fn new(config: MailboxConfig) -> Self {
        Self {
            config,
            http: http_client(),
            known: Mutex::default(),
            passwords: tokio::sync::Mutex::default(),
        }
    }

    pub fn addresses(&self) -> &Addresses {
        &self.config.addresses
    }

    fn known(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    async fn open(
        &self,
        mailbox: &str,
    ) -> Result<
        async_imap::Session<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>,
        MailboxError,
    > {
        let password = self.api_password(mailbox).await?;
        connect(&self.config.host, self.config.imap_port, mailbox, &password)
            .await
            .map_err(|error| MailboxError(error.0))
    }

    /// The API's app password for the mailbox. The server only gives one to
    /// someone logged in to the account, so the first time (and after a
    /// restart) the main password is swapped for a one-time one, the app
    /// password is made with it, and the employee's password is put back. The
    /// employee's mail client may fail for that moment only.
    async fn api_password(&self, mailbox: &str) -> Result<String, MailboxError> {
        let mut passwords = self.passwords.lock().await;
        if let Some(password) = passwords.api.get(mailbox) {
            return Ok(password.clone());
        }
        let id = self.create(mailbox).await?;
        let once = random_secret();
        self.patch_password(&id, &once).await?;
        let made = self.new_api_password(mailbox, &once).await;
        // The employee's password goes back whether or not that worked.
        let login = passwords.login.get(mailbox).cloned().flatten();
        let back = self
            .patch_password(&id, &login.unwrap_or_else(random_secret))
            .await;
        let password = made?;
        back?;
        passwords.api.insert(mailbox.to_owned(), password.clone());
        Ok(password)
    }

    /// Replaces the API's app passwords of the mailbox with a new one.
    async fn new_api_password(
        &self,
        mailbox: &str,
        password: &str,
    ) -> Result<String, MailboxError> {
        let found = self
            .jmap_as(
                mailbox,
                password,
                json!([
                    ["x:AppPassword/query", {}, "0"],
                    ["x:AppPassword/get", {
                        "#ids": {"resultOf": "0", "name": "x:AppPassword/query", "path": "/ids"},
                        "properties": ["id", "description"],
                    }, "1"],
                ]),
            )
            .await?;
        let old: Vec<&str> = found
            .get(1)
            .and_then(|result| result["list"].as_array())
            .map(|list| {
                list.iter()
                    .filter(|entry| entry["description"] == API_PASSWORD_DESCRIPTION)
                    .filter_map(|entry| entry["id"].as_str())
                    .collect()
            })
            .unwrap_or_default();
        let results = self
            .jmap_as(
                mailbox,
                password,
                json!([["x:AppPassword/set", {
                    "destroy": old,
                    "create": {"new": {"description": API_PASSWORD_DESCRIPTION}},
                }, "0"]]),
            )
            .await?;
        results
            .first()
            .and_then(|result| result["created"]["new"]["secret"].as_str())
            .filter(|secret| !secret.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                let reason = results
                    .first()
                    .map(|result| result["notCreated"]["new"]["type"].to_string())
                    .unwrap_or_default();
                MailboxError(format!("API password not created: {reason}"))
            })
    }

    /// Sets the account's main password, keeping its app passwords. `secret`
    /// is a PHC hash or a plain one-time password; the server hashes the latter.
    async fn patch_password(&self, id: &str, secret: &str) -> Result<(), MailboxError> {
        let results = self
            .jmap(json!([["x:Account/set", {
                "update": {id: {"credentials/0/secret": secret}},
            }, "0"]]))
            .await?;
        if results
            .first()
            .is_some_and(|result| result["updated"].get(id).is_some())
        {
            Ok(())
        } else {
            let reason = results
                .first()
                .map(|result| result["notUpdated"][id]["type"].to_string())
                .unwrap_or_default();
            Err(MailboxError(format!("mailbox password not set: {reason}")))
        }
    }

    /// One JMAP request to the server's management objects, as the
    /// environment's own account.
    async fn jmap(&self, calls: Value) -> Result<Vec<Value>, MailboxError> {
        self.jmap_as(&self.config.account, &self.config.account_password, calls)
            .await
    }

    /// One JMAP request as the given account.
    async fn jmap_as(
        &self,
        user: &str,
        password: &str,
        calls: Value,
    ) -> Result<Vec<Value>, MailboxError> {
        let fail =
            |error: &dyn std::fmt::Display| MailboxError(format!("mail server API: {error}"));
        let response = self
            .http
            .post(format!("{}/jmap/", self.config.admin_url))
            .basic_auth(user, Some(password))
            .json(&json!({
                "using": ["urn:ietf:params:jmap:core", "urn:stalwart:jmap"],
                "methodCalls": calls,
            }))
            .send()
            .await
            .map_err(|error| fail(&error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(fail(&status));
        }
        let body: Value = response.json().await.map_err(|error| fail(&error))?;
        let responses = body["methodResponses"]
            .as_array()
            .ok_or_else(|| fail(&"no method responses"))?;
        Ok(responses.iter().map(|call| call[1].clone()).collect())
    }

    /// The server's id of a mail domain.
    async fn domain_id(&self, domain: &str) -> Result<String, MailboxError> {
        let results = self
            .jmap(json!([["x:Domain/query", {"filter": {"name": domain}}, "0"]]))
            .await?;
        results
            .first()
            .and_then(|result| result["ids"].as_array())
            .and_then(|ids| ids.first())
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| MailboxError(format!("the mail server has no domain {domain}")))
    }

    /// The server's id of the account with exactly that name in the domain.
    /// Names repeat across domains (dev and prod share them), so the domain is
    /// part of it.
    async fn find(&self, name: &str, domain_id: &str) -> Result<Option<String>, MailboxError> {
        let results = self
            .jmap(json!([
                ["x:Account/query", {"filter": {"name": name, "domainId": domain_id}}, "0"],
                ["x:Account/get", {
                    "#ids": {"resultOf": "0", "name": "x:Account/query", "path": "/ids"},
                    "properties": ["id", "name", "domainId"],
                }, "1"],
            ]))
            .await?;
        Ok(results
            .get(1)
            .and_then(|result| result["list"].as_array())
            .and_then(|accounts| {
                accounts.iter().find(|account| {
                    account["name"].as_str() == Some(name)
                        && account["domainId"].as_str() == Some(domain_id)
                })
            })
            .and_then(|account| account["id"].as_str())
            .map(str::to_owned))
    }

    /// The account's id, creating it first if it does not exist. A new
    /// account gets a random password nobody knows, until
    /// [`Mailboxes::set_password`] gives it the employee's.
    async fn create(&self, mailbox: &str) -> Result<String, MailboxError> {
        let (name, domain) = split_mailbox(mailbox)?;
        let domain_id = self.domain_id(domain).await?;
        if let Some(id) = self.find(name, &domain_id).await? {
            return Ok(id);
        }
        let results = self
            .jmap(json!([["x:Account/set", {"create": {"new": {
                "@type": "User",
                "name": name,
                "domainId": domain_id,
                "description": "amasOn employee mailbox",
                "credentials": {"0": {"@type": "Password", "secret": random_secret()}},
            }}}, "0"]]))
            .await?;
        let created = results
            .first()
            .and_then(|result| result["created"]["new"]["id"].as_str())
            .map(str::to_owned);
        // Another request may have created it in the meantime.
        match created {
            Some(id) => Ok(id),
            None => match self.find(name, &domain_id).await? {
                Some(id) => Ok(id),
                None => {
                    let reason = results
                        .first()
                        .map(|result| result["notCreated"]["new"]["type"].to_string())
                        .unwrap_or_default();
                    Err(MailboxError(format!("mailbox not created: {reason}")))
                }
            },
        }
    }
}

/// A password nobody will type: 64 random hexadecimal digits.
fn random_secret() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// The account name and the domain of a mailbox address.
fn split_mailbox(mailbox: &str) -> Result<(&str, &str), MailboxError> {
    mailbox
        .rsplit_once('@')
        .ok_or_else(|| MailboxError("mailbox without domain".to_owned()))
}

/// HTTPS with the same TLS as IMAP (ring and the system's roots), so the API
/// has a single crypto provider.
fn http_client() -> reqwest::Client {
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    // The deprecation points to aws-lc-rs, which this crate does not link.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .expect("the HTTP client settings are fixed")
}

impl Mailboxes for StalwartMailboxes {
    fn ensure(&self, mailbox: &str) -> MailboxFuture<'_, ()> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            if self.known().contains(&mailbox) {
                return Ok(());
            }
            self.create(&mailbox).await?;
            self.known().insert(mailbox);
            Ok(())
        })
    }

    fn set_password(&self, mailbox: &str, hash: Option<String>) -> MailboxFuture<'_, ()> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let mut passwords = self.passwords.lock().await;
            let id = match hash {
                Some(_) => Some(self.create(&mailbox).await?),
                None => {
                    let (name, domain) = split_mailbox(&mailbox)?;
                    let domain_id = self.domain_id(domain).await?;
                    self.find(name, &domain_id).await?
                }
            };
            if let Some(id) = id {
                let secret = hash.clone().unwrap_or_else(random_secret);
                self.patch_password(&id, &secret).await?;
                self.known().insert(mailbox.clone());
                passwords.login.insert(mailbox, hash);
            }
            Ok(())
        })
    }

    fn send(&self, mailbox: &str, mail: NewMail) -> MailboxFuture<'_, u64> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let invalid = |what: &str| MailboxError(format!("invalid {what} address"));
            let from = mailbox.parse::<Mailbox>().map_err(|_| invalid("sender"))?;
            let host = from.email.domain().to_owned();
            let header_id = format!("<{}@{host}>", uuid::Uuid::new_v4());
            let mut builder = Message::builder()
                .from(from)
                .subject(mail.subject.clone())
                .message_id(Some(header_id.clone()));
            for recipient in &mail.to {
                builder = builder.to(recipient
                    .parse::<Mailbox>()
                    .map_err(|_| invalid("recipient"))?);
            }
            let message = with_content(builder, &mail.body, &mail.attachments)
                .map_err(|error| MailboxError(error.0))?;
            let raw = message.formatted();
            let mailer = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&self.config.host)
                .map_err(|error| MailboxError(format!("SMTP host: {error}")))?
                .port(self.config.smtp_port)
                .credentials(Credentials::new(
                    mailbox.clone(),
                    self.api_password(&mailbox).await?,
                ))
                .build();
            mailer
                .send(message)
                .await
                .map_err(|error| MailboxError(format!("SMTP: {error}")))?;
            // Submission does not keep a copy: the sender's Sent folder gets it here.
            let fail = |error: async_imap::error::Error| MailboxError(format!("IMAP: {error}"));
            let mut session = self.open(&mailbox).await?;
            // The copy gets a UID from UIDNEXT on: find it there by its Message-ID.
            let next = session
                .select(SENT_FOLDER)
                .await
                .map_err(fail)?
                .uid_next
                .unwrap_or(1);
            session
                .append(SENT_FOLDER, Some("(\\Seen)"), None, &raw)
                .await
                .map_err(fail)?;
            session.select(SENT_FOLDER).await.map_err(fail)?;
            let fetches: Vec<_> = session
                .uid_fetch(
                    format!("{next}:*"),
                    "(UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])",
                )
                .await
                .map_err(fail)?
                .try_collect()
                .await
                .map_err(fail)?;
            let uid = fetches
                .iter()
                .filter(|fetch| {
                    fetch.header().is_some_and(|header| {
                        String::from_utf8_lossy(header).contains(header_id.as_str())
                    })
                })
                .filter_map(|fetch| fetch.uid)
                .max()
                .ok_or_else(|| MailboxError("sent copy not found".to_owned()))?;
            let _ = session.logout().await;
            Ok(message_id(Folder::Sent, uid))
        })
    }

    fn list(&self, mailbox: &str, folder: Folder) -> MailboxFuture<'_, Vec<StoredMail>> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let fail = |error: async_imap::error::Error| MailboxError(format!("IMAP: {error}"));
            let mut session = self.open(&mailbox).await?;
            let selected = session.examine(folder_name(folder)).await.map_err(fail)?;
            let mut found = Vec::new();
            if selected.exists > 0 {
                let fetches: Vec<_> = session
                    .uid_fetch("1:*", "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER])")
                    .await
                    .map_err(fail)?
                    .try_collect()
                    .await
                    .map_err(fail)?;
                for fetch in &fetches {
                    let Some((uid, raw)) = fetch.uid.zip(fetch.header()) else {
                        continue;
                    };
                    let seen = (folder == Folder::Inbox).then(|| {
                        fetch
                            .flags()
                            .any(|flag| matches!(flag, async_imap::types::Flag::Seen))
                    });
                    let received = fetch.internal_date().map(|date| date.timestamp());
                    if let Some(mail) = read_mail(
                        message_id(folder, uid),
                        raw,
                        seen,
                        received,
                        &self.config.verifier,
                    ) {
                        // Only the headers were read: the files are not there.
                        found.push(StoredMail {
                            attachments: Vec::new(),
                            ..mail
                        });
                    }
                }
            }
            let _ = session.logout().await;
            found.sort_by(|a, b| b.sent_at.cmp(&a.sent_at).then(b.id.cmp(&a.id)));
            Ok(found)
        })
    }

    fn get(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, Option<StoredMail>> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let Some((folder, uid)) = split_id(id) else {
                return Ok(None);
            };
            let fail = |error: async_imap::error::Error| MailboxError(format!("IMAP: {error}"));
            let mut session = self.open(&mailbox).await?;
            session.examine(folder_name(folder)).await.map_err(fail)?;
            let fetches: Vec<_> = session
                .uid_fetch(uid.to_string(), "(UID FLAGS INTERNALDATE BODY.PEEK[])")
                .await
                .map_err(fail)?
                .try_collect()
                .await
                .map_err(fail)?;
            let _ = session.logout().await;
            Ok(fetches
                .iter()
                .find(|fetch| fetch.uid == Some(uid))
                .and_then(|fetch| {
                    let seen = (folder == Folder::Inbox).then(|| {
                        fetch
                            .flags()
                            .any(|flag| matches!(flag, async_imap::types::Flag::Seen))
                    });
                    let received = fetch.internal_date().map(|date| date.timestamp());
                    read_mail(id, fetch.body()?, seen, received, &self.config.verifier)
                }))
        })
    }

    fn set_seen(&self, mailbox: &str, id: u64, seen: bool) -> MailboxFuture<'_, bool> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let Some((Folder::Inbox, uid)) = split_id(id) else {
                return Ok(false);
            };
            let fail = |error: async_imap::error::Error| MailboxError(format!("IMAP: {error}"));
            let mut session = self.open(&mailbox).await?;
            session.select("INBOX").await.map_err(fail)?;
            let change = if seen {
                "+FLAGS (\\Seen)"
            } else {
                "-FLAGS (\\Seen)"
            };
            let updates: Vec<_> = session
                .uid_store(uid.to_string(), change)
                .await
                .map_err(fail)?
                .try_collect()
                .await
                .map_err(fail)?;
            let _ = session.logout().await;
            Ok(updates.iter().any(|fetch| fetch.uid == Some(uid)))
        })
    }

    fn delete(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, bool> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let Some((folder, uid)) = split_id(id) else {
                return Ok(false);
            };
            let fail = |error: async_imap::error::Error| MailboxError(format!("IMAP: {error}"));
            let mut session = self.open(&mailbox).await?;
            session.select(folder_name(folder)).await.map_err(fail)?;
            let marked: Vec<_> = session
                .uid_store(uid.to_string(), "+FLAGS (\\Deleted)")
                .await
                .map_err(fail)?
                .try_collect()
                .await
                .map_err(fail)?;
            let found = marked.iter().any(|fetch| fetch.uid == Some(uid));
            if found {
                // UID EXPUNGE removes only this message, not others a mail
                // client may have marked deleted and not expunged yet.
                let _: Vec<_> = session
                    .uid_expunge(uid.to_string())
                    .await
                    .map_err(fail)?
                    .try_collect()
                    .await
                    .map_err(fail)?;
            }
            let _ = session.logout().await;
            Ok(found)
        })
    }
}

/// Mailboxes in memory, for the tests of the API. Sending delivers to the
/// other mailboxes of the public domain at once, as the server does, and
/// gives every message the verdict of local mail.
#[derive(Debug, Default)]
pub struct MemoryMailboxes {
    state: Mutex<MemoryState>,
}

#[derive(Debug, Default)]
struct MemoryState {
    /// `(mailbox, stored)`, in the order they arrived.
    mail: Vec<(String, StoredMail)>,
    created: HashSet<String>,
    /// The password hash each mailbox has; absent or `None` means none.
    passwords: HashMap<String, Option<String>>,
    next_uid: u32,
    /// Messages that went to addresses outside the server.
    outside: Vec<(String, NewMail)>,
}

impl MemoryMailboxes {
    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The mailboxes created so far.
    pub fn created(&self) -> HashSet<String> {
        self.lock().created.clone()
    }

    /// The password hash a mailbox has, if any.
    pub fn password_of(&self, mailbox: &str) -> Option<String> {
        self.lock()
            .passwords
            .get(&mailbox.to_lowercase())
            .cloned()
            .flatten()
    }

    /// What left the server, with the address it went to.
    pub fn outside(&self) -> Vec<(String, NewMail)> {
        self.lock().outside.clone()
    }

    /// Puts a message from outside in a mailbox, as the server would after
    /// receiving it. Returns its id.
    pub fn receive(&self, mailbox: &str, mut mail: StoredMail) -> u64 {
        let mut state = self.lock();
        state.next_uid += 1;
        mail.id = message_id(Folder::Inbox, state.next_uid);
        mail.seen = Some(false);
        let id = mail.id;
        state.mail.push((mailbox.to_lowercase(), mail));
        id
    }
}

impl Mailboxes for MemoryMailboxes {
    fn ensure(&self, mailbox: &str) -> MailboxFuture<'_, ()> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            self.lock().created.insert(mailbox);
            Ok(())
        })
    }

    fn set_password(&self, mailbox: &str, hash: Option<String>) -> MailboxFuture<'_, ()> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let mut state = self.lock();
            if hash.is_some() {
                state.created.insert(mailbox.clone());
            }
            if state.created.contains(&mailbox) {
                state.passwords.insert(mailbox, hash);
            }
            Ok(())
        })
    }

    fn send(&self, mailbox: &str, mail: NewMail) -> MailboxFuture<'_, u64> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let mut state = self.lock();
            if !state.created.contains(&mailbox) {
                return Err(MailboxError("no such mailbox".to_owned()));
            }
            let sent_at = 1_800_000_000 + i64::from(state.next_uid);
            let sender = mailbox.clone();
            let stored = |id, seen| StoredMail {
                id,
                from: sender.clone(),
                to: mail.to.clone(),
                subject: mail.subject.clone(),
                body: mail.body.clone(),
                sent_at,
                seen,
                verdict: Verdict::Local,
                attachments: mail.attachments.clone(),
            };
            for recipient in &mail.to {
                if state.created.contains(recipient) {
                    state.next_uid += 1;
                    let copy = stored(message_id(Folder::Inbox, state.next_uid), Some(false));
                    state.mail.push((recipient.clone(), copy));
                } else {
                    state.outside.push((recipient.clone(), mail.clone()));
                }
            }
            state.next_uid += 1;
            let id = message_id(Folder::Sent, state.next_uid);
            state.mail.push((mailbox, stored(id, None)));
            Ok(id)
        })
    }

    fn list(&self, mailbox: &str, folder: Folder) -> MailboxFuture<'_, Vec<StoredMail>> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            Ok(self
                .lock()
                .mail
                .iter()
                .rev()
                .filter(|(owner, mail)| {
                    *owner == mailbox && split_id(mail.id).is_some_and(|(f, _)| f == folder)
                })
                .map(|(_, mail)| StoredMail {
                    attachments: Vec::new(),
                    ..mail.clone()
                })
                .collect())
        })
    }

    fn get(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, Option<StoredMail>> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            Ok(self
                .lock()
                .mail
                .iter()
                .find(|(owner, mail)| *owner == mailbox && mail.id == id)
                .map(|(_, mail)| mail.clone()))
        })
    }

    fn set_seen(&self, mailbox: &str, id: u64, seen: bool) -> MailboxFuture<'_, bool> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let mut state = self.lock();
            let Some((_, mail)) = state
                .mail
                .iter_mut()
                .find(|(owner, mail)| *owner == mailbox && mail.id == id && mail.seen.is_some())
            else {
                return Ok(false);
            };
            mail.seen = Some(seen);
            Ok(true)
        })
    }

    fn delete(&self, mailbox: &str, id: u64) -> MailboxFuture<'_, bool> {
        let mailbox = mailbox.to_lowercase();
        Box::pin(async move {
            let mut state = self.lock();
            let before = state.mail.len();
            state
                .mail
                .retain(|(owner, mail)| !(*owner == mailbox && mail.id == id));
            Ok(state.mail.len() < before)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses() -> Addresses {
        Addresses {
            internal_domain: "amason.com".to_owned(),
            public_domain: "amas0n.me".to_owned(),
        }
    }

    #[test]
    fn employees_have_their_mailbox_in_the_public_domain() {
        let addresses = addresses();
        assert_eq!(
            addresses.mailbox("Ana@Amason.com").as_deref(),
            Some("ana@amas0n.me")
        );
        assert_eq!(addresses.mailbox("partner@example.com"), None);
        assert_eq!(addresses.corporate("ana@amas0n.me"), "ana@amason.com");
        assert_eq!(
            addresses.corporate("Partner@Example.com"),
            "partner@example.com"
        );
        assert!(addresses.is_own("x@amas0n.me") && addresses.is_own("x@amason.com"));
        assert!(!addresses.is_own("x@example.com"));
    }

    #[test]
    fn ids_keep_folder_and_uid_apart() {
        assert_eq!(
            split_id(message_id(Folder::Inbox, 7)),
            Some((Folder::Inbox, 7))
        );
        assert_eq!(
            split_id(message_id(Folder::Sent, 7)),
            Some((Folder::Sent, 7))
        );
        assert_ne!(message_id(Folder::Inbox, 7), message_id(Folder::Sent, 7));
        assert_eq!(split_id(5 << 32), None);
        assert_eq!(split_id(0), None);
    }

    const LOCAL: &str = "From: ana@amas0n.me\r\nTo: bob@amas0n.me, Carla@Amas0n.me\r\n\
        Subject: Route\r\nDate: Mon, 21 Dec 2026 10:00:00 +0100\r\n\r\nSee you.\r\n";

    #[test]
    fn mail_from_an_account_of_the_server_is_local() {
        let mail = read_mail(1, LOCAL.as_bytes(), Some(true), None, "mail.amas0n.me").unwrap();
        assert_eq!(mail.from, "ana@amas0n.me");
        assert_eq!(mail.to, ["bob@amas0n.me", "carla@amas0n.me"]);
        assert_eq!(mail.subject, "Route");
        assert_eq!(mail.body, "See you.");
        assert_eq!(mail.sent_at, 1_797_843_600);
        assert_eq!(mail.verdict, Verdict::Local);
    }

    #[test]
    fn mail_from_outside_carries_the_servers_verdict() {
        let with = |verdict: &str| {
            let raw = format!(
                "Authentication-Results: {verdict}\r\nFrom: partner@example.com\r\n\
                 To: ana@amas0n.me\r\nSubject: Hi\r\n\r\nBody\r\n"
            );
            read_mail(1, raw.as_bytes(), Some(false), Some(5), "mail.amas0n.me")
                .unwrap()
                .verdict
        };
        assert_eq!(
            with("mail.amas0n.me; dmarc=pass header.from=example.com"),
            Verdict::Authenticated
        );
        assert_eq!(
            with("mail.amas0n.me; dmarc=fail header.from=example.com"),
            Verdict::NotAuthenticated
        );
        // A verdict the sender wrote, with another host name, proves nothing.
        assert_eq!(
            with("mx.example.com; dmarc=pass header.from=example.com"),
            Verdict::NotAuthenticated
        );
    }

    #[test]
    fn a_message_without_date_keeps_when_it_arrived() {
        let raw = "From: a@amas0n.me\r\nSubject: x\r\n\r\ny\r\n";
        let mail = read_mail(1, raw.as_bytes(), None, Some(42), "mail.amas0n.me").unwrap();
        assert_eq!(mail.sent_at, 42);
    }

    #[tokio::test]
    async fn memory_mailboxes_deliver_like_the_server() {
        let boxes = MemoryMailboxes::default();
        for mailbox in ["ana@amas0n.me", "bob@amas0n.me"] {
            boxes.ensure(mailbox).await.unwrap();
        }
        let mail = NewMail {
            to: vec!["bob@amas0n.me".to_owned(), "partner@example.com".to_owned()],
            subject: "Hi".to_owned(),
            body: "Body".to_owned(),
            attachments: Vec::new(),
        };
        let sent = boxes.send("ana@amas0n.me", mail).await.unwrap();
        let inbox = boxes.list("bob@amas0n.me", Folder::Inbox).await.unwrap();
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].seen, Some(false));
        assert!(
            boxes
                .list("ana@amas0n.me", Folder::Inbox)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            boxes.list("ana@amas0n.me", Folder::Sent).await.unwrap()[0].id,
            sent
        );
        assert_eq!(boxes.outside()[0].0, "partner@example.com");
        assert!(
            boxes
                .set_seen("bob@amas0n.me", inbox[0].id, true)
                .await
                .unwrap()
        );
        assert!(!boxes.set_seen("ana@amas0n.me", sent, true).await.unwrap());
        assert!(
            boxes
                .get("ana@amas0n.me", inbox[0].id)
                .await
                .unwrap()
                .is_none()
        );
    }
}
