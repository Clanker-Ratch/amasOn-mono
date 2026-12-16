use std::sync::Arc;

use chrono::Utc;
use domain::mail::{Folder, Message, MessageSummary, NewMessage};
use sqlx::MySqlPool;

use super::external::is_collaborator;
use super::inbound::{Delivery, InboundMail, MailSink, SinkFuture};
use super::repo::{MessageRepo, Recipient, StoredMessage};
use super::transport::{MailTransport, OutgoingMail};
use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::tables::sql;

/// Rules of mail. The main one: an employee only ever sees messages they
/// sent or received. Messages to collaborators also leave through SMTP.
pub struct MailService<R> {
    repo: R,
    database: MySqlPool,
    /// `None` switches external mail off (no SMTP settings).
    transport: Option<Arc<dyn MailTransport>>,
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
        }
    }

    pub fn with_transport(mut self, transport: Arc<dyn MailTransport>) -> Self {
        self.transport = Some(transport);
        self
    }

    pub async fn send(&self, user: &CurrentUser, message: NewMessage) -> Result<Message, AppError> {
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
        // Deliver before storing: a message that did not leave must not sit
        // in the sent folder as if it had.
        if !external.is_empty() {
            self.deliver(user, &external, &message).await?;
        }
        let stored = self
            .repo
            .insert(
                Some(user.id),
                user.email.clone(),
                recipients,
                message,
                Utc::now(),
            )
            .await?;
        Ok(view(&stored, user))
    }

    async fn deliver(
        &self,
        user: &CurrentUser,
        to: &[String],
        message: &NewMessage,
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
        };
        transport.send(mail).await.map_err(|error| {
            eprintln!("external mail failed: {}", error.0);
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
    pub async fn receive(
        &self,
        internal_domain: &str,
        mailbox: &str,
        mail: &InboundMail,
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
        self.repo
            .insert(sender_id, from, recipients, message, Utc::now())
            .await?;
        Ok(Delivery::Delivered)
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
            to: message.to.iter().map(|to| to.email.clone()).collect(),
            subject: message.subject.clone(),
            sent_at: message.sent_at,
            read,
        },
        body: message.body.clone(),
    }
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
}

impl<R: MessageRepo> MailSink for IncomingMail<R> {
    fn deliver<'a>(&'a self, mailbox: &'a str, mail: &'a InboundMail) -> SinkFuture<'a> {
        Box::pin(async move {
            self.service
                .receive(&self.internal_domain, mailbox, mail)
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

    #[test]
    fn only_collaborators_leave_the_system() {
        assert_eq!(destination("collaborator"), Destination::External);
        assert_eq!(destination("employee"), Destination::Internal);
        assert_eq!(destination("admin"), Destination::Internal);
    }
}
