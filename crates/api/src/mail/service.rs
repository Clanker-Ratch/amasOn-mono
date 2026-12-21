use std::sync::Arc;

use chrono::Utc;
use domain::mail::{
    Attachment, Folder, InboundOrigin, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS,
    MAX_ATTACHMENTS_TOTAL_BYTES, Message, MessageSummary, NewMessage, attachment_name,
    attachment_type,
};
use files_service::{DocumentStorage, Storage};
use sqlx::MySqlPool;
use uuid::Uuid;

use super::external::is_collaborator;
use super::repo::{MessageRepo, NewAttachment, Recipient, Sender, StoredAttachment, StoredMessage};
use crate::audit;
use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::notifications::{NotificationKind, Notifications};
use crate::tables::sql;
use mail_service::{
    Delivery, InboundMail, MailFile, MailSink, MailTransport, OutgoingMail, SinkFuture,
};

/// Rules of mail. The main one: an employee only ever sees messages they
/// sent or received. Messages to collaborators also leave through SMTP.
pub struct MailService<R> {
    repo: R,
    database: MySqlPool,
    /// `None` switches external mail off (no SMTP settings).
    transport: Option<Arc<dyn MailTransport>>,
    /// Tells each recipient's open web that a message arrived.
    notifications: Notifications,
}

/// Where an address leads, from the `app_user` row it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    /// An active employee or admin: the message stays in the system.
    Internal,
    /// An active collaborator: the message is also sent over SMTP.
    External,
}

impl<R: MessageRepo> MailService<R> {
    pub fn new(repo: R, database: MySqlPool) -> Self {
        Self {
            repo,
            database,
            transport: None,
            notifications: Notifications::new(),
        }
    }

    pub fn with_notifications(mut self, notifications: Notifications) -> Self {
        self.notifications = notifications;
        self
    }

    /// Tells every recipient of a stored message. Outside collaborators get
    /// it too, but only employees can open the socket.
    fn announce(&self, stored: &StoredMessage) {
        for recipient in &stored.to {
            self.notifications
                .notify(recipient.user_id, NotificationKind::MailReceived, stored.id);
        }
    }

    pub fn with_transport(mut self, transport: Arc<dyn MailTransport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Sends a message with its files, already checked by [`check_attachments`].
    pub async fn send(
        &self,
        user: &CurrentUser,
        message: NewMessage,
        files: Vec<MailFile>,
        storage: &Storage,
    ) -> Result<Message, AppError> {
        let message = message
            .normalize()
            .map_err(|error| AppError::Unprocessable {
                code: "INVALID_MESSAGE",
                message: error.to_string(),
            })?;
        let mut recipients = Vec::with_capacity(message.to.len());
        let mut external = Vec::new();
        for email in &message.to {
            let row: Option<(i32, String)> = sqlx::query_as(&sql(
                "SELECT id, type FROM {prefix}app_user WHERE email = ? AND active = 1 AND type IN ('employee', 'admin', 'collaborator')",
            ))
            .bind(email)
            .fetch_optional(&self.database)
            .await
            .map_err(|_| AppError::Internal("Mail recipient lookup failed".into()))?;
            let found = row.map(|(id, kind)| (id, destination(&kind)));
            let user_id = match classify(&user.email, email, found) {
                Ok((id, Destination::Internal)) => id,
                Ok((id, Destination::External)) => {
                    // The rule of COM-02, kept in one place for every caller.
                    if !is_collaborator(&self.database, email).await? {
                        return Err(not_a_collaborator());
                    }
                    external.push(email.clone());
                    id
                }
                Err(error) => return Err(error),
            };
            recipients.push(Recipient {
                user_id,
                email: email.clone(),
                read_at: None,
            });
        }
        let attachments = store_files(storage, &files).await?;
        // Deliver before storing: a message that did not leave must not sit
        // in the sent folder as if it had.
        let stored = async {
            if !external.is_empty() {
                self.deliver(user, &external, &message, files).await?;
            }
            self.repo
                .insert(
                    Sender {
                        id: Some(user.id),
                        email: user.email.clone(),
                        inbound_origin: None,
                    },
                    recipients,
                    message,
                    attachments.clone(),
                    Utc::now(),
                )
                .await
        }
        .await;
        match stored {
            Ok(stored) => {
                self.announce(&stored);
                Ok(view(&stored, user))
            }
            Err(error) => {
                remove_files(storage, &attachments).await;
                Err(error)
            }
        }
    }

    async fn deliver(
        &self,
        user: &CurrentUser,
        to: &[String],
        message: &NewMessage,
        attachments: Vec<MailFile>,
    ) -> Result<(), AppError> {
        let Some(transport) = &self.transport else {
            return Err(AppError::Unavailable {
                code: "EXTERNAL_MAIL_UNAVAILABLE",
                message: "external mail is not configured",
            });
        };
        let mail = OutgoingMail {
            sender: user.email.clone(),
            to: to.to_vec(),
            subject: message.subject.clone(),
            body: message.body.clone(),
            attachments,
        };
        transport.send(mail).await.map_err(|error| {
            eprintln!("external mail failed: {}", error.0);
            AppError::Unavailable {
                code: "EXTERNAL_MAIL_FAILED",
                message: "the message could not be sent",
            }
        })
    }

    /// Sends a mail the system writes, such as the invoice of a manual order
    /// (PED-03), to any address: unlike an employee's message it is not
    /// limited to collaborators (PO, December 17) and is kept in no mailbox.
    /// `sender` is the employee it comes from, who gets the replies.
    pub async fn send_notice(&self, mail: OutgoingMail) -> Result<(), AppError> {
        let Some(transport) = &self.transport else {
            return Err(AppError::Unavailable {
                code: "EXTERNAL_MAIL_UNAVAILABLE",
                message: "external mail is not configured",
            });
        };
        transport.send(mail).await.map_err(|error| {
            eprintln!("notice mail failed: {}", error.0);
            AppError::Unavailable {
                code: "EXTERNAL_MAIL_FAILED",
                message: "the message could not be sent",
            }
        })
    }

    /// Delivers a message that arrived from outside to an internal mailbox
    /// (COM-04). Anyone may write in (PO, December 16), authenticated or not
    /// (issue 197). A sender without an account is stored with no sender id,
    /// so it is in nobody's sent folder. So is a registered user's address
    /// that Gmail did not authenticate, because `From` is trivially forged.
    /// Its `from` still shows that address: what is guaranteed is only that
    /// the message is not attributed to the user's account.
    /// Its files follow the same limits as sent ones: those that break them
    /// are left out and the message is still delivered.
    pub async fn receive(
        &self,
        internal_domain: &str,
        mailbox: &str,
        mail: &InboundMail,
        storage: &Storage,
    ) -> Result<Delivery, AppError> {
        let lookup = |email: String, kinds: &'static str| async move {
            sqlx::query_scalar::<_, i32>(&sql(&format!(
                "SELECT id FROM {{prefix}}app_user WHERE email = ? AND active = 1 AND type IN ({kinds})"
            )))
            .bind(email)
            .fetch_optional(&self.database)
            .await
            .map_err(|_| AppError::Internal("Incoming mail lookup failed".into()))
        };
        let address = format!("{mailbox}@{internal_domain}");
        let Some(recipient_id) = lookup(address.clone(), "'employee', 'admin'").await? else {
            return Ok(Delivery::UnknownMailbox);
        };
        let from = mail.from.trim().to_lowercase();
        let registered = lookup(from.clone(), "'collaborator', 'employee', 'admin'").await?;
        let sender_id = sender_account(registered, mail.authenticated);
        let internal_address = from
            .rsplit_once('@')
            .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(internal_domain));
        let origin = if mail.authenticated {
            InboundOrigin::Verified
        } else if internal_address || registered.is_some() {
            InboundOrigin::UnverifiedIdentity
        } else {
            // registered only covers active accounts eligible for attribution.
            // This lookup also detects imitation of former employees and customers.
            let known: bool = sqlx::query_scalar(&sql(
                "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE email = ?)",
            ))
            .bind(&from)
            .fetch_one(&self.database)
            .await
            .map_err(|_| AppError::Internal("Incoming mail lookup failed".into()))?;
            if known {
                InboundOrigin::UnverifiedIdentity
            } else {
                InboundOrigin::Unverified
            }
        };
        if !mail.authenticated {
            // The domain is enough to spot a pattern; the full address stays out of logs.
            let domain = from
                .rsplit_once('@')
                .map_or("unknown", |(_, domain)| domain);
            let outcome = if registered.is_some() {
                "names a registered user, delivered as an external sender"
            } else {
                "delivered as an external sender"
            };
            eprintln!(
                "incoming mail {} from {domain} not authenticated ({}): {outcome}",
                mail.id, mail.checks
            );
        }
        let message = NewMessage {
            to: vec![address.clone()],
            subject: mail.subject.clone(),
            body: mail.body.clone(),
        };
        let recipients = vec![Recipient {
            user_id: recipient_id,
            email: address,
            read_at: None,
        }];
        let files = accept_incoming(&mail.attachments);
        if files.len() < mail.attachments.len() {
            eprintln!(
                "incoming mail {}: left out {} of {} attachments over the limits",
                mail.id,
                mail.attachments.len() - files.len(),
                mail.attachments.len()
            );
        }
        let attachments = store_files(storage, &files).await?;
        let stored = self
            .repo
            .insert(
                Sender {
                    id: sender_id,
                    email: from,
                    inbound_origin: Some(origin),
                },
                recipients,
                message,
                attachments.clone(),
                Utc::now(),
            )
            .await;
        match stored {
            Ok(stored) => self.announce(&stored),
            Err(error) => {
                remove_files(storage, &attachments).await;
                return Err(error);
            }
        }
        Ok(Delivery::Delivered)
    }

    /// The bytes of one attachment, for the sender or a recipient of its
    /// message only. Every download is written to the audit log.
    pub async fn download(
        &self,
        user: &CurrentUser,
        id: u64,
        attachment_id: u64,
        storage: &Storage,
    ) -> Result<(StoredAttachment, Vec<u8>), AppError> {
        let message = match self.repo.get(id).await? {
            Some(message) if is_participant(&message, user) => message,
            _ => return Err(AppError::NotFound("message")),
        };
        let attachment = message
            .attachments
            .into_iter()
            .find(|attachment| attachment.id == attachment_id)
            .ok_or(AppError::NotFound("attachment"))?;
        let key = Uuid::parse_str(&attachment.key)
            .map_err(|_| AppError::Internal("Invalid stored attachment key".into()))?;
        let size = usize::try_from(attachment.size_bytes)
            .map_err(|_| AppError::Internal("Invalid stored attachment size".into()))?;
        let bytes = storage.read(key, size).await?;
        let audit_id = i64::try_from(attachment.id)
            .map_err(|_| AppError::Internal("Invalid stored attachment id".into()))?;
        let mut tx = self.database.begin().await.map_err(audit_error)?;
        audit::record(
            &mut tx,
            user.id,
            "download",
            "message_attachment",
            audit_id,
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(audit_error)?;
        Ok((attachment, bytes))
    }

    pub async fn list(
        &self,
        user: &CurrentUser,
        folder: Folder,
    ) -> Result<Vec<MessageSummary>, AppError> {
        let messages = self.repo.list(user.id, folder).await?;
        Ok(messages
            .iter()
            .map(|message| view(message, user).summary)
            .collect())
    }

    pub async fn get(&self, user: &CurrentUser, id: u64) -> Result<Message, AppError> {
        match self.repo.get(id).await? {
            Some(message) if is_participant(&message, user) => Ok(view(&message, user)),
            _ => Err(AppError::NotFound("message")),
        }
    }

    /// Only a recipient can mark a message read or unread: the read state
    /// is theirs, not the sender's.
    pub async fn set_read(
        &self,
        user: &CurrentUser,
        id: u64,
        read: bool,
    ) -> Result<Message, AppError> {
        let message = self.get(user, id).await?;
        if message.summary.read.is_none() {
            return Err(AppError::Unprocessable {
                code: "NOT_A_RECIPIENT",
                message: "only a recipient can mark a message as read".to_owned(),
            });
        }
        let read_at = read.then(Utc::now);
        match self.repo.set_read_at(id, user.id, read_at).await? {
            Some(message) => Ok(view(&message, user)),
            None => Err(AppError::NotFound("message")),
        }
    }
}

/// The account a received message is filed under. Only mail Gmail
/// authenticated is ever attributed to a registered user: otherwise anyone
/// could write in their name and fill their sent folder.
fn sender_account(registered: Option<i32>, authenticated: bool) -> Option<i32> {
    registered.filter(|_| authenticated)
}

fn is_participant(message: &StoredMessage, user: &CurrentUser) -> bool {
    message.sender_id == Some(user.id) || message.to.iter().any(|to| to.user_id == user.id)
}

/// The message as `user` sees it: `read` is their own read state.
fn view(message: &StoredMessage, user: &CurrentUser) -> Message {
    let read = message
        .to
        .iter()
        .find(|to| to.user_id == user.id)
        .map(|to| to.read_at.is_some());
    Message {
        summary: MessageSummary {
            id: message.id,
            from: message.from.clone(),
            inbound_origin: message.inbound_origin,
            to: message.to.iter().map(|to| to.email.clone()).collect(),
            subject: message.subject.clone(),
            sent_at: message.sent_at,
            read,
        },
        body: message.body.clone(),
        attachments: message
            .attachments
            .iter()
            .map(|attachment| Attachment {
                id: attachment.id,
                name: attachment.name.clone(),
                mime_type: attachment.mime_type.clone(),
                size_bytes: attachment.size_bytes,
            })
            .collect(),
    }
}

/// Checks one file to attach and returns it with its clean name and type.
pub fn check_attachment(name: &str, declared: &str, bytes: Vec<u8>) -> Result<MailFile, AppError> {
    let name = attachment_name(name).ok_or_else(|| AppError::Unprocessable {
        code: "INVALID_ATTACHMENT",
        message: "an attachment needs a file name of at most 255 characters".to_owned(),
    })?;
    let mime_type = attachment_type(declared, &name).ok_or_else(|| AppError::Unprocessable {
        code: "ATTACHMENT_TYPE_NOT_ALLOWED",
        message: format!(
            "{name}: only PDF, images, text, CSV and office documents can be attached"
        ),
    })?;
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(AppError::TooLarge {
            code: "ATTACHMENT_TOO_LARGE",
            message: "each attachment must be at most 10 MiB",
        });
    }
    Ok(MailFile {
        name,
        mime_type: mime_type.to_owned(),
        bytes,
    })
}

/// Checks how many files a message has and how much they weigh together.
pub fn check_attachments(files: &[MailFile]) -> Result<(), AppError> {
    if files.len() > MAX_ATTACHMENTS {
        return Err(AppError::Unprocessable {
            code: "TOO_MANY_ATTACHMENTS",
            message: format!("a message can have at most {MAX_ATTACHMENTS} attachments"),
        });
    }
    if files.iter().map(|file| file.bytes.len()).sum::<usize>() > MAX_ATTACHMENTS_TOTAL_BYTES {
        return Err(AppError::TooLarge {
            code: "ATTACHMENTS_TOO_LARGE",
            message: "the attachments of a message must add up to at most 15 MiB",
        });
    }
    Ok(())
}

/// The files of an incoming message that fit the limits, in their order.
fn accept_incoming(files: &[MailFile]) -> Vec<MailFile> {
    let mut accepted: Vec<MailFile> = Vec::new();
    let mut total = 0;
    for file in files {
        let Ok(file) = check_attachment(&file.name, &file.mime_type, file.bytes.clone()) else {
            continue;
        };
        if accepted.len() == MAX_ATTACHMENTS
            || total + file.bytes.len() > MAX_ATTACHMENTS_TOTAL_BYTES
        {
            continue;
        }
        total += file.bytes.len();
        accepted.push(file);
    }
    accepted
}

/// Puts the files in the document storage. If one fails, the others are removed.
async fn store_files(
    storage: &Storage,
    files: &[MailFile],
) -> Result<Vec<NewAttachment>, AppError> {
    let mut stored = Vec::with_capacity(files.len());
    for file in files {
        let key = Uuid::new_v4();
        if let Err(error) = storage.store(key, &file.bytes).await {
            remove_files(storage, &stored).await;
            return Err(error.into());
        }
        stored.push(NewAttachment {
            name: file.name.clone(),
            mime_type: file.mime_type.clone(),
            size_bytes: file.bytes.len() as u64,
            key: key.to_string(),
        });
    }
    Ok(stored)
}

/// Best effort: a file left behind is harmless, as nothing points to it.
async fn remove_files(storage: &Storage, files: &[NewAttachment]) {
    for file in files {
        if let Ok(key) = Uuid::parse_str(&file.key) {
            let _ = storage.remove(key).await;
        }
    }
}

fn audit_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Attachment download could not be audited".into())
}

fn destination(user_type: &str) -> Destination {
    if user_type == "collaborator" {
        Destination::External
    } else {
        Destination::Internal
    }
}

/// Decides what to do with one recipient. `found` is the active user with
/// that address, if any. An unknown address in the sender's own domain is a
/// typo (422); anywhere else it is not a registered collaborator (409).
fn classify(
    sender: &str,
    recipient: &str,
    found: Option<(i32, Destination)>,
) -> Result<(i32, Destination), AppError> {
    if let Some(found) = found {
        return Ok(found);
    }
    let domain = |address: &str| {
        address
            .rsplit_once('@')
            .map(|(_, domain)| domain.to_owned())
    };
    if domain(sender) == domain(recipient) {
        Err(AppError::Unprocessable {
            code: "UNKNOWN_RECIPIENT",
            message: format!("{recipient} is not an employee"),
        })
    } else {
        Err(not_a_collaborator())
    }
}

fn not_a_collaborator() -> AppError {
    AppError::Conflict {
        code: "RECIPIENT_NOT_COLLABORATOR",
        message: "external mail can only go to registered collaborators",
    }
}

/// The service as the destination of the IMAP reader.
pub struct IncomingMail<R> {
    pub service: Arc<MailService<R>>,
    pub internal_domain: String,
    /// Where the files of incoming mail are kept.
    pub storage: Storage,
}

impl<R: MessageRepo> MailSink for IncomingMail<R> {
    fn deliver<'a>(&'a self, mailbox: &'a str, mail: &'a InboundMail) -> SinkFuture<'a> {
        Box::pin(async move {
            self.service
                .receive(&self.internal_domain, mailbox, mail, &self.storage)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_users_keep_their_destination() {
        let found = Some((7, Destination::External));
        assert_eq!(
            classify("a@amason.com", "b@example.com", found).unwrap(),
            (7, Destination::External)
        );
    }

    #[test]
    fn unknown_outside_address_is_a_conflict() {
        let error = classify("a@amason.com", "b@example.com", None).unwrap_err();
        assert!(matches!(
            error,
            AppError::Conflict {
                code: "RECIPIENT_NOT_COLLABORATOR",
                ..
            }
        ));
    }

    #[test]
    fn unknown_address_in_the_company_domain_is_unprocessable() {
        let error = classify("a@amason.com", "nobody@amason.com", None).unwrap_err();
        assert!(matches!(error, AppError::Unprocessable { .. }));
    }

    #[test]
    fn only_authenticated_mail_is_attributed_to_a_registered_user() {
        assert_eq!(sender_account(Some(7), true), Some(7));
        // A forged From naming a registered user stays an external sender.
        assert_eq!(sender_account(Some(7), false), None);
        assert_eq!(sender_account(None, false), None);
        assert_eq!(sender_account(None, true), None);
    }

    fn file(name: &str, mime: &str, size: usize) -> MailFile {
        MailFile {
            name: name.to_owned(),
            mime_type: mime.to_owned(),
            bytes: vec![0; size],
        }
    }

    #[test]
    fn attachments_keep_to_their_type_and_size() {
        let ok = check_attachment("dir/offer.pdf", "application/octet-stream", vec![1]).unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.mime_type.as_str()),
            ("offer.pdf", "application/pdf")
        );
        let refused =
            |name: &str, mime: &str, size: usize| match check_attachment(name, mime, vec![0; size])
                .unwrap_err()
            {
                AppError::Unprocessable { code, .. } | AppError::TooLarge { code, .. } => code,
                other => panic!("{other:?}"),
            };
        assert_eq!(
            refused("run.exe", "application/x-msdownload", 1),
            "ATTACHMENT_TYPE_NOT_ALLOWED"
        );
        assert_eq!(refused("", "application/pdf", 1), "INVALID_ATTACHMENT");
        assert_eq!(
            refused("big.pdf", "application/pdf", MAX_ATTACHMENT_BYTES + 1),
            "ATTACHMENT_TOO_LARGE"
        );
        assert!(
            check_attachment("max.pdf", "application/pdf", vec![0; MAX_ATTACHMENT_BYTES]).is_ok()
        );

        let six = vec![file("a.txt", "text/plain", 1); MAX_ATTACHMENTS + 1];
        assert!(matches!(
            check_attachments(&six),
            Err(AppError::Unprocessable {
                code: "TOO_MANY_ATTACHMENTS",
                ..
            })
        ));
        let heavy = vec![file("a.pdf", "application/pdf", 8 * 1024 * 1024); 2];
        assert!(matches!(
            check_attachments(&heavy),
            Err(AppError::TooLarge {
                code: "ATTACHMENTS_TOO_LARGE",
                ..
            })
        ));
        assert!(check_attachments(&heavy[..1]).is_ok());
    }

    #[test]
    fn incoming_files_over_the_limits_are_left_out() {
        let mut files = vec![
            file("virus.exe", "application/octet-stream", 1),
            file("huge.pdf", "application/pdf", MAX_ATTACHMENT_BYTES + 1),
            file("a.pdf", "application/pdf", 8 * 1024 * 1024),
            file("b.pdf", "application/pdf", 8 * 1024 * 1024),
        ];
        files.extend(vec![file("n.txt", "text/plain", 1); MAX_ATTACHMENTS]);
        let kept = accept_incoming(&files);
        let names: Vec<&str> = kept.iter().map(|file| file.name.as_str()).collect();
        // b.pdf would pass 15 MiB in total; then only five files fit.
        assert_eq!(names, ["a.pdf", "n.txt", "n.txt", "n.txt", "n.txt"]);
    }

    #[test]
    fn only_collaborators_leave_the_system() {
        assert_eq!(destination("collaborator"), Destination::External);
        assert_eq!(destination("employee"), Destination::Internal);
        assert_eq!(destination("admin"), Destination::Internal);
    }
}
