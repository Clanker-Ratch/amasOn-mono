use std::future::Future;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use domain::mail::{Folder, NewMessage};

use crate::error::AppError;

/// A message as stored, with every recipient's read state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMessage {
    pub id: u64,
    /// `None` when the sender has no account: mail that came in from outside.
    pub sender_id: Option<i32>,
    pub from: String,
    pub to: Vec<Recipient>,
    pub subject: String,
    pub body: String,
    pub sent_at: DateTime<Utc>,
}

/// One recipient of a message. Read state is per recipient, like
/// `mensaje_destinatario.leido_en` in the data model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    pub user_id: i32,
    pub email: String,
    pub read_at: Option<DateTime<Utc>>,
}

/// Storage of internal mail. The in-memory version below is used until the
/// provisional MariaDB tables (BD-02) exist; a MariaDB version replaces it
/// without changing the service or the handlers.
pub trait MessageRepo: Send + Sync + 'static {
    /// Stores a validated message and returns it with its new id.
    /// `sender_id` is `None` for a sender without an account.
    fn insert(
        &self,
        sender_id: Option<i32>,
        from: String,
        recipients: Vec<Recipient>,
        message: NewMessage,
        sent_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<StoredMessage, AppError>> + Send;

    /// Messages in a user's folder, newest first.
    fn list(
        &self,
        user: i32,
        folder: Folder,
    ) -> impl Future<Output = Result<Vec<StoredMessage>, AppError>> + Send;

    fn get(&self, id: u64) -> impl Future<Output = Result<Option<StoredMessage>, AppError>> + Send;

    /// Sets when a recipient read the message (`None` marks it unread).
    /// Returns the updated message, or `None` if the user is not a recipient.
    fn set_read_at(
        &self,
        id: u64,
        recipient: i32,
        read_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<Option<StoredMessage>, AppError>> + Send;
}

/// Keeps messages in memory: they are lost when the API stops.
#[derive(Debug, Default)]
pub struct InMemoryMessages {
    messages: Mutex<Vec<StoredMessage>>,
}

impl InMemoryMessages {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<StoredMessage>> {
        // A panic while holding the lock cannot leave a half-written message
        // (each change is a single push or field write), so keep going.
        self.messages
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl MessageRepo for InMemoryMessages {
    async fn insert(
        &self,
        sender_id: Option<i32>,
        from: String,
        recipients: Vec<Recipient>,
        message: NewMessage,
        sent_at: DateTime<Utc>,
    ) -> Result<StoredMessage, AppError> {
        let mut messages = self.lock();
        let stored = StoredMessage {
            id: messages.len() as u64 + 1,
            sender_id,
            from,
            to: recipients,
            subject: message.subject,
            body: message.body,
            sent_at,
        };
        messages.push(stored.clone());
        Ok(stored)
    }

    async fn list(&self, user: i32, folder: Folder) -> Result<Vec<StoredMessage>, AppError> {
        Ok(self
            .lock()
            .iter()
            .rev()
            .filter(|message| match folder {
                Folder::Inbox => message.to.iter().any(|recipient| recipient.user_id == user),
                Folder::Sent => message.sender_id == Some(user),
            })
            .cloned()
            .collect())
    }

    async fn get(&self, id: u64) -> Result<Option<StoredMessage>, AppError> {
        Ok(self.lock().iter().find(|message| message.id == id).cloned())
    }

    async fn set_read_at(
        &self,
        id: u64,
        recipient: i32,
        read_at: Option<DateTime<Utc>>,
    ) -> Result<Option<StoredMessage>, AppError> {
        let mut messages = self.lock();
        let Some(message) = messages.iter_mut().find(|message| message.id == id) else {
            return Ok(None);
        };
        let Some(entry) = message.to.iter_mut().find(|to| to.user_id == recipient) else {
            return Ok(None);
        };
        entry.read_at = read_at;
        Ok(Some(message.clone()))
    }
}
