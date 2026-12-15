use chrono::Utc;
use domain::mail::{Folder, Message, MessageSummary, NewMessage};
use sqlx::MySqlPool;

use super::repo::{MessageRepo, Recipient, StoredMessage};
use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::tables::sql;

/// Rules of internal mail. The main one: an employee only ever sees
/// messages they sent or received.
pub struct MailService<R> {
    repo: R,
    database: MySqlPool,
}

impl<R: MessageRepo> MailService<R> {
    pub fn new(repo: R, database: MySqlPool) -> Self {
        Self { repo, database }
    }

    pub async fn send(&self, user: &CurrentUser, message: NewMessage) -> Result<Message, AppError> {
        let message = message
            .normalize()
            .map_err(|error| AppError::Unprocessable {
                code: "INVALID_MESSAGE",
                message: error.to_string(),
            })?;
        let mut recipients = Vec::with_capacity(message.to.len());
        for email in &message.to {
            let user_id = sqlx::query_scalar(
                &sql("SELECT id FROM {prefix}app_user WHERE email = ? AND active = 1 AND type IN ('employee', 'admin')"),
            )
            .bind(email)
            .fetch_optional(&self.database)
            .await
            .map_err(|_| AppError::Internal("Mail recipient lookup failed".into()))?
            .ok_or_else(|| AppError::Unprocessable {
                code: "UNKNOWN_RECIPIENT",
                message: format!("{email} is not an employee"),
            })?;
            recipients.push(Recipient {
                user_id,
                email: email.clone(),
                read_at: None,
            });
        }
        let stored = self
            .repo
            .insert(user, recipients, message, Utc::now())
            .await?;
        Ok(view(&stored, user))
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

fn is_participant(message: &StoredMessage, user: &CurrentUser) -> bool {
    message.sender_id == user.id || message.to.iter().any(|to| to.user_id == user.id)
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
