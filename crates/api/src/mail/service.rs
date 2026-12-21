use std::sync::Arc;

use chrono::{DateTime, Utc};
use domain::mail::{
    Attachment, Folder, InboundOrigin, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS,
    MAX_ATTACHMENTS_TOTAL_BYTES, Message, MessageSummary, NewMessage, attachment_name,
    attachment_type,
};
use sqlx::MySqlPool;

use super::external::is_collaborator;
use crate::audit;
use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::tables::sql;
use mail_service::{
    Addresses, MailFile, MailTransport, Mailboxes, NewMail, OutgoingMail, StoredMail, Verdict,
};

/// Rules of mail. Every employee has their own mailbox on the mail server
/// (PO, December 21, 2026), and the API reads and writes it for them: no
/// message is kept in the database. An employee only ever sees their own
/// mailbox.
#[derive(Clone)]
pub struct MailService {
    /// `None` when the environment has no mail server: mail answers 503.
    mailboxes: Option<(Arc<dyn Mailboxes>, Addresses)>,
    database: MySqlPool,
    /// Mail the system sends on its own, such as invoices. `None` switches it off.
    transport: Option<Arc<dyn MailTransport>>,
}

/// Where an address leads, from the `app_user` row it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    /// An active employee or admin: their mailbox on the server.
    Internal,
    /// An active collaborator: the message leaves the server.
    External,
}

impl MailService {
    pub fn new(database: MySqlPool) -> Self {
        Self {
            mailboxes: None,
            database,
            transport: None,
        }
    }

    pub fn with_mailboxes(mut self, mailboxes: Arc<dyn Mailboxes>, addresses: Addresses) -> Self {
        self.mailboxes = Some((mailboxes, addresses));
        self
    }

    pub fn with_transport(mut self, transport: Arc<dyn MailTransport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// The address of an employee's mailbox on the server, or `None` when the
    /// environment has no mail server or the account is outside the company
    /// domain. It does not create the mailbox.
    pub fn mailbox_address(&self, email: &str) -> Option<String> {
        let (_, addresses) = self.mailboxes.as_ref()?;
        addresses.mailbox(email)
    }

    /// The mail server and the caller's mailbox on it, which is created the
    /// first time it is needed.
    async fn mailbox_of(
        &self,
        user: &CurrentUser,
    ) -> Result<(&dyn Mailboxes, &Addresses, String), AppError> {
        let Some((mailboxes, addresses)) = &self.mailboxes else {
            return Err(AppError::Unavailable {
                code: "MAIL_UNAVAILABLE",
                message: "this environment has no mail server",
            });
        };
        let mailbox = addresses
            .mailbox(&user.email)
            .ok_or(AppError::Unavailable {
                code: "MAIL_UNAVAILABLE",
                message: "this account has no address in the company domain",
            })?;
        mailboxes.ensure(&mailbox).await.map_err(server_error)?;
        Ok((mailboxes.as_ref(), addresses, mailbox))
    }

    /// Sends a message with its files, already checked by [`check_attachments`].
    /// Colleagues get it in their mailbox, collaborators by mail, and the
    /// sender keeps a copy in Sent.
    pub async fn send(
        &self,
        user: &CurrentUser,
        message: NewMessage,
        files: Vec<MailFile>,
    ) -> Result<Message, AppError> {
        let message = message
            .normalize()
            .map_err(|error| AppError::Unprocessable {
                code: "INVALID_MESSAGE",
                message: error.to_string(),
            })?;
        let (mailboxes, addresses, mailbox) = self.mailbox_of(user).await?;
        let mut to = Vec::with_capacity(message.to.len());
        for email in &message.to {
            let row: Option<(i32, String)> = sqlx::query_as(&sql(
                "SELECT id, type FROM {prefix}app_user WHERE email = ? AND active = 1 AND type IN ('employee', 'admin', 'collaborator')",
            ))
            .bind(email)
            .fetch_optional(&self.database)
            .await
            .map_err(|_| AppError::Internal("Mail recipient lookup failed".into()))?;
            let found = row.map(|(id, kind)| (id, destination(&kind)));
            match classify(&user.email, email, found)? {
                (_, Destination::Internal) => {
                    let colleague = addresses.mailbox(email).ok_or(AppError::Unprocessable {
                        code: "UNKNOWN_RECIPIENT",
                        message: format!("{email} has no mailbox in the company domain"),
                    })?;
                    mailboxes.ensure(&colleague).await.map_err(server_error)?;
                    to.push(colleague);
                }
                (_, Destination::External) => {
                    // The rule of COM-02, kept in one place for every caller.
                    if !is_collaborator(&self.database, email).await? {
                        return Err(not_a_collaborator());
                    }
                    to.push(email.clone());
                }
            }
        }
        let mail = NewMail {
            to,
            subject: message.subject,
            body: message.body,
            attachments: files,
        };
        let id = mailboxes.send(&mailbox, mail).await.map_err(|error| {
            eprintln!("mail not sent: {}", error.0);
            AppError::Unavailable {
                code: "MAIL_SEND_FAILED",
                message: "the message could not be sent",
            }
        })?;
        let sent = self.fetch(user, id).await?;
        self.audit(user, "create", id).await?;
        Ok(sent)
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

    /// One attached file, by its position in the message (from 1). Every
    /// download is written to the audit log, under the message's id.
    pub async fn download(
        &self,
        user: &CurrentUser,
        id: u64,
        attachment_id: u64,
    ) -> Result<MailFile, AppError> {
        let (mailboxes, _, mailbox) = self.mailbox_of(user).await?;
        let message = mailboxes
            .get(&mailbox, id)
            .await
            .map_err(server_error)?
            .ok_or(AppError::NotFound("message"))?;
        let file = usize::try_from(attachment_id)
            .ok()
            .and_then(|position| position.checked_sub(1))
            .and_then(|index| message.attachments.into_iter().nth(index))
            .ok_or(AppError::NotFound("attachment"))?;
        let audit_id =
            i64::try_from(id).map_err(|_| AppError::Internal("Invalid message id".into()))?;
        let mut tx = self.database.begin().await.map_err(audit_error)?;
        audit::record(
            &mut tx,
            user.id,
            "download",
            "message_attachment",
            audit_id,
            None,
            Some(serde_json::json!({"attachment": attachment_id, "name": file.name})),
        )
        .await?;
        tx.commit().await.map_err(audit_error)?;
        Ok(file)
    }

    pub async fn list(
        &self,
        user: &CurrentUser,
        folder: Folder,
    ) -> Result<Vec<MessageSummary>, AppError> {
        let (mailboxes, addresses, mailbox) = self.mailbox_of(user).await?;
        let messages = mailboxes
            .list(&mailbox, folder)
            .await
            .map_err(server_error)?;
        let mut summaries = Vec::with_capacity(messages.len());
        for message in &messages {
            summaries.push(self.view(addresses, message).await?.summary);
        }
        Ok(summaries)
    }

    /// Opening a message is written to the audit log: it is the receiving
    /// side of the mail the log shows (COM-01).
    pub async fn get(&self, user: &CurrentUser, id: u64) -> Result<Message, AppError> {
        let message = self.fetch(user, id).await?;
        self.audit(user, "read", id).await?;
        Ok(message)
    }

    async fn audit(&self, user: &CurrentUser, action: &str, id: u64) -> Result<(), AppError> {
        let id = i64::try_from(id).map_err(|_| AppError::Internal("Invalid message id".into()))?;
        let mut tx = self.database.begin().await.map_err(audit_error)?;
        audit::record(
            &mut tx,
            user.id,
            action,
            "message",
            id,
            None,
            Some(serde_json::json!({"mail": if action == "create" { "sent" } else { "opened" }})),
        )
        .await?;
        tx.commit().await.map_err(audit_error)
    }

    async fn fetch(&self, user: &CurrentUser, id: u64) -> Result<Message, AppError> {
        let (mailboxes, addresses, mailbox) = self.mailbox_of(user).await?;
        match mailboxes.get(&mailbox, id).await.map_err(server_error)? {
            Some(message) => self.view(addresses, &message).await,
            None => Err(AppError::NotFound("message")),
        }
    }

    /// Only a message in the inbox can be marked read or unread: in Sent
    /// there is nothing to read.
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
        let (mailboxes, _, mailbox) = self.mailbox_of(user).await?;
        if !mailboxes
            .set_seen(&mailbox, id, read)
            .await
            .map_err(server_error)?
        {
            return Err(AppError::NotFound("message"));
        }
        let mut message = message;
        message.summary.read = Some(read);
        Ok(message)
    }

    /// Deletes a message from the caller's own mailbox, inbox or Sent, for
    /// good. An id of another mailbox is not found there, so it gets 404 like
    /// a message that never existed. The deletion is audited with what the
    /// message was, without its body.
    pub async fn delete(&self, user: &CurrentUser, id: u64) -> Result<(), AppError> {
        let message = self.fetch(user, id).await?;
        let (mailboxes, _, mailbox) = self.mailbox_of(user).await?;
        if !mailboxes.delete(&mailbox, id).await.map_err(server_error)? {
            return Err(AppError::NotFound("message"));
        }
        let audit_id =
            i64::try_from(id).map_err(|_| AppError::Internal("Invalid message id".into()))?;
        let mut tx = self.database.begin().await.map_err(audit_error)?;
        audit::record(
            &mut tx,
            user.id,
            "delete",
            "message",
            audit_id,
            Some(serde_json::json!({
                "from": message.summary.from,
                "to": message.summary.to,
                "subject": message.summary.subject,
            })),
            None,
        )
        .await?;
        tx.commit().await.map_err(audit_error)
    }

    /// The message as the API shows it: employees with their address in the
    /// database, and where it came from (COM-06).
    async fn view(&self, addresses: &Addresses, message: &StoredMail) -> Result<Message, AppError> {
        let from = addresses.corporate(&message.from);
        let inbound_origin = match message.verdict {
            Verdict::Local => None,
            Verdict::Authenticated => Some(InboundOrigin::Verified),
            Verdict::NotAuthenticated => Some(self.unverified_origin(addresses, &from).await?),
        };
        Ok(Message {
            summary: MessageSummary {
                id: message.id,
                from,
                inbound_origin,
                to: message
                    .to
                    .iter()
                    .map(|address| addresses.corporate(address))
                    .collect(),
                subject: message.subject.clone(),
                sent_at: DateTime::<Utc>::from_timestamp(message.sent_at, 0).unwrap_or_default(),
                read: message.seen,
            },
            body: message.body.clone(),
            attachments: message
                .attachments
                .iter()
                .zip(1..)
                .map(|(file, id)| Attachment {
                    id,
                    name: file.name.clone(),
                    mime_type: file.mime_type.clone(),
                    size_bytes: file.bytes.len() as u64,
                })
                .collect(),
        })
    }

    /// An unverified message that names one of our domains or any account,
    /// even a former one, may be imitating someone: the web warns about it.
    async fn unverified_origin(
        &self,
        addresses: &Addresses,
        from: &str,
    ) -> Result<InboundOrigin, AppError> {
        if addresses.is_own(from) {
            return Ok(InboundOrigin::UnverifiedIdentity);
        }
        let known: bool = sqlx::query_scalar(&sql(
            "SELECT EXISTS(SELECT 1 FROM {prefix}app_user WHERE email = ?)",
        ))
        .bind(from)
        .fetch_one(&self.database)
        .await
        .map_err(|_| AppError::Internal("Mail sender lookup failed".into()))?;
        Ok(if known {
            InboundOrigin::UnverifiedIdentity
        } else {
            InboundOrigin::Unverified
        })
    }
}

/// The mail server failed or could not be reached. The detail is logged.
fn server_error(error: mail_service::MailboxError) -> AppError {
    eprintln!("mail server: {}", error.0);
    AppError::Unavailable {
        code: "MAIL_UNAVAILABLE",
        message: "the mail server is not available",
    }
}

fn audit_error(_: sqlx::Error) -> AppError {
    AppError::Internal("The mail action could not be audited".into())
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
    fn only_collaborators_leave_the_system() {
        assert_eq!(destination("collaborator"), Destination::External);
        assert_eq!(destination("employee"), Destination::Internal);
        assert_eq!(destination("admin"), Destination::Internal);
    }
}
