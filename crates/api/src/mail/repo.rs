use std::future::Future;
use std::sync::Mutex;

use chrono::{DateTime, NaiveDateTime, SubsecRound, Utc};
use domain::mail::{Folder, NewMessage};
use sqlx::MySqlPool;

use crate::error::AppError;
use crate::tables::sql;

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

/// Storage of mail. The API uses [`MariaDbMessages`]; [`InMemoryMessages`]
/// keeps the service tests free of a database.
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

/// Keeps messages in memory: they are lost when the API stops. Only for tests.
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

/// Messages in the `message` and `message_recipient` tables (COM-08), so
/// mail survives a restart.
#[derive(Debug, Clone)]
pub struct MariaDbMessages {
    database: MySqlPool,
}

impl MariaDbMessages {
    pub fn new(database: MySqlPool) -> Self {
        Self { database }
    }

    /// Loads the messages `filter` selects, newest first, with their recipients.
    /// `filter` is a condition on `m` and binds `value`.
    async fn load(&self, filter: &str, value: i64) -> Result<Vec<StoredMessage>, AppError> {
        // A message without an account keeps its address in `sender_email`;
        // one with an account shows the account's current email.
        let rows: Vec<MessageRow> = sqlx::query_as(&sql(&format!(
            "SELECT m.id, m.sender_id, COALESCE(s.email, m.sender_email), m.subject, m.body,
                    DATE_FORMAT(m.sent_at, '%Y-%m-%d %H:%i:%s'), r.user_id, u.email,
                    DATE_FORMAT(r.read_at, '%Y-%m-%d %H:%i:%s')
             FROM {{prefix}}message m
             LEFT JOIN {{prefix}}app_user s ON s.id = m.sender_id
             JOIN {{prefix}}message_recipient r ON r.message_id = m.id
             JOIN {{prefix}}app_user u ON u.id = r.user_id
             WHERE m.status = 'sent' AND {filter}
             ORDER BY m.sent_at DESC, m.id DESC, r.id"
        )))
        .bind(value)
        .fetch_all(&self.database)
        .await
        .map_err(storage_error)?;
        let mut messages: Vec<StoredMessage> = Vec::new();
        for (id, sender_id, from, subject, body, sent_at, user_id, email, read_at) in rows {
            let recipient = Recipient {
                user_id,
                email,
                read_at: read_at.as_deref().map(parse_time).transpose()?,
            };
            let id =
                u64::try_from(id).map_err(|_| AppError::Internal("Invalid message id".into()))?;
            match messages.last_mut() {
                Some(message) if message.id == id => message.to.push(recipient),
                _ => messages.push(StoredMessage {
                    id,
                    sender_id,
                    from: from.unwrap_or_default(),
                    to: vec![recipient],
                    subject,
                    body,
                    sent_at: parse_time(&sent_at.unwrap_or_default())?,
                }),
            }
        }
        Ok(messages)
    }
}

type MessageRow = (
    i64,
    Option<i32>,
    Option<String>,
    String,
    String,
    Option<String>,
    i32,
    String,
    Option<String>,
);

impl MessageRepo for MariaDbMessages {
    async fn insert(
        &self,
        sender_id: Option<i32>,
        from: String,
        recipients: Vec<Recipient>,
        message: NewMessage,
        sent_at: DateTime<Utc>,
    ) -> Result<StoredMessage, AppError> {
        // `sent_at` is a DATETIME: keep what is returned equal to what is stored.
        let sent_at = sent_at.trunc_subsecs(0);
        // The table keeps an address only for a sender without an account.
        let sender_email = sender_id.is_none().then(|| from.clone());
        let mut tx = self.database.begin().await.map_err(storage_error)?;
        let id = sqlx::query(&sql(
            "INSERT INTO {prefix}message (sender_id, sender_email, subject, body, status, sent_at)
             VALUES (?, ?, ?, ?, 'sent', ?)",
        ))
        .bind(sender_id)
        .bind(sender_email)
        .bind(&message.subject)
        .bind(&message.body)
        .bind(format_time(sent_at))
        .execute(&mut *tx)
        .await
        .map_err(storage_error)?
        .last_insert_id();
        for recipient in &recipients {
            sqlx::query(&sql(
                "INSERT INTO {prefix}message_recipient (message_id, user_id, type) VALUES (?, ?, 'to')",
            ))
            .bind(id)
            .bind(recipient.user_id)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        }
        tx.commit().await.map_err(storage_error)?;
        Ok(StoredMessage {
            id,
            sender_id,
            from,
            to: recipients,
            subject: message.subject,
            body: message.body,
            sent_at,
        })
    }

    async fn list(&self, user: i32, folder: Folder) -> Result<Vec<StoredMessage>, AppError> {
        let filter = match folder {
            Folder::Inbox => {
                "m.id IN (SELECT message_id FROM {prefix}message_recipient WHERE user_id = ?)"
            }
            Folder::Sent => "m.sender_id = ?",
        };
        self.load(filter, i64::from(user)).await
    }

    async fn get(&self, id: u64) -> Result<Option<StoredMessage>, AppError> {
        let Ok(id) = i64::try_from(id) else {
            return Ok(None);
        };
        Ok(self.load("m.id = ?", id).await?.pop())
    }

    async fn set_read_at(
        &self,
        id: u64,
        recipient: i32,
        read_at: Option<DateTime<Utc>>,
    ) -> Result<Option<StoredMessage>, AppError> {
        let Ok(key) = i64::try_from(id) else {
            return Ok(None);
        };
        let found: Option<i64> = sqlx::query_scalar(&sql(
            "SELECT id FROM {prefix}message_recipient WHERE message_id = ? AND user_id = ?",
        ))
        .bind(key)
        .bind(recipient)
        .fetch_optional(&self.database)
        .await
        .map_err(storage_error)?;
        let Some(row) = found else {
            return Ok(None);
        };
        sqlx::query(&sql(
            "UPDATE {prefix}message_recipient SET read_at = ? WHERE id = ?",
        ))
        .bind(read_at.map(format_time))
        .bind(row)
        .execute(&self.database)
        .await
        .map_err(storage_error)?;
        self.get(id).await
    }
}

/// Dates are stored in UTC, like every other DATETIME the API writes.
fn format_time(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M:%S").to_string()
}

fn parse_time(value: &str) -> Result<DateTime<Utc>, AppError> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .map(|time| time.and_utc())
        .map_err(|_| AppError::Internal("Invalid stored message date".into()))
}

fn storage_error(_: sqlx::Error) -> AppError {
    AppError::Internal("Mail storage failed".into())
}
