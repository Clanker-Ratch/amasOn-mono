use std::sync::Arc;

use chrono::Utc;
use domain::mail::{Folder, Message, MessageSummary, NewMessage};

use super::repo::{MessageRepo, StoredMessage};
use crate::auth::{CurrentUser, UserDirectory};
use crate::error::AppError;

/// Rules of internal mail. The main one: an employee only ever sees
/// messages they sent or received.
pub struct MailService<R> {
    repo: R,
    users: Arc<UserDirectory>,
}

impl<R: MessageRepo> MailService<R> {
    pub fn new(repo: R, users: Arc<UserDirectory>) -> Self {
        Self { repo, users }
    }

    pub async fn send(&self, user: &CurrentUser, message: NewMessage) -> Result<Message, AppError> {
        let message = message
            .normalize()
            .map_err(|error| AppError::Unprocessable {
                code: "INVALID_MESSAGE",
                message: error.to_string(),
            })?;
        if let Some(unknown) = message.to.iter().find(|email| !self.users.contains(email)) {
            return Err(AppError::Unprocessable {
                code: "UNKNOWN_RECIPIENT",
                message: format!("{unknown} is not an employee"),
            });
        }
        let stored = self.repo.insert(&user.email, message, Utc::now()).await?;
        Ok(view(&stored, user))
    }

    pub async fn list(
        &self,
        user: &CurrentUser,
        folder: Folder,
    ) -> Result<Vec<MessageSummary>, AppError> {
        let messages = self.repo.list(&user.email, folder).await?;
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
        match self.repo.set_read_at(id, &user.email, read_at).await? {
            Some(message) => Ok(view(&message, user)),
            None => Err(AppError::NotFound("message")),
        }
    }
}

fn is_participant(message: &StoredMessage, user: &CurrentUser) -> bool {
    message.from == user.email || message.to.iter().any(|to| to.email == user.email)
}

/// The message as `user` sees it: `read` is their own read state.
fn view(message: &StoredMessage, user: &CurrentUser) -> Message {
    let read = message
        .to
        .iter()
        .find(|to| to.email == user.email)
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
