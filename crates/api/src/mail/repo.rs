use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDateTime, SubsecRound, Utc};
use domain::mail::{Folder, InboundOrigin, NewMessage};
use sqlx::MySqlPool;

use crate::error::AppError;
use crate::tables::sql;

/// A message as stored, with every recipient's read state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMessage {
    pub id: u64,
    /// An attributed sender can still be an external sender verified by Gmail.
    pub sender_id: Option<i32>,
    pub from: String,
    pub inbound_origin: Option<InboundOrigin>,
    pub to: Vec<Recipient>,
    pub subject: String,
    pub body: String,
    pub sent_at: DateTime<Utc>,
    /// Only filled by [`MessageRepo::get`]: lists do not show attachments.
    pub attachments: Vec<StoredAttachment>,
}

pub struct Sender {
    pub id: Option<i32>,
    pub email: String,
    pub inbound_origin: Option<InboundOrigin>,
}

/// A file of a message (`message_attachment`). `key` names its bytes in the
/// document storage, as `file_path` does for a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAttachment {
    pub id: u64,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub key: String,
}

/// A file to record with a new message, already in the document storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAttachment {
    pub name: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub key: String,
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
        sender: Sender,
        recipients: Vec<Recipient>,
        message: NewMessage,
        attachments: Vec<NewAttachment>,
        sent_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<StoredMessage, AppError>> + Send;

    /// Messages in a user's folder, newest first.
    fn list(
        &self,
        user: i32,
        folder: Folder,
    ) -> impl Future<Output = Result<Vec<StoredMessage>, AppError>> + Send;

    /// One message with its attachments.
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
        sender: Sender,
        recipients: Vec<Recipient>,
        message: NewMessage,
        attachments: Vec<NewAttachment>,
        sent_at: DateTime<Utc>,
    ) -> Result<StoredMessage, AppError> {
        let mut messages = self.lock();
        let first = messages
            .iter()
            .map(|message| message.attachments.len() as u64)
            .sum::<u64>();
        let stored = StoredMessage {
            id: messages.len() as u64 + 1,
            sender_id: sender.id,
            from: sender.email,
            inbound_origin: sender.inbound_origin,
            to: recipients,
            subject: message.subject,
            body: message.body,
            sent_at,
            attachments: attachments
                .into_iter()
                .zip(first + 1..)
                .map(|(file, id)| StoredAttachment {
                    id,
                    name: file.name,
                    mime_type: file.mime_type,
                    size_bytes: file.size_bytes,
                    key: file.key,
                })
                .collect(),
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
            .map(|message| StoredMessage {
                attachments: Vec::new(),
                ..message.clone()
            })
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
    has_inbound_origin: Arc<AtomicBool>,
}

impl MariaDbMessages {
    pub fn new(database: MySqlPool) -> Self {
        Self {
            database,
            has_inbound_origin: Arc::new(AtomicBool::new(false)),
        }
    }

    // The deploy can reach dev before the database team runs script 0015.
    // Retry an absent column on the next request, but stop querying metadata
    // once the additive change is visible.
    async fn supports_inbound_origin(&self) -> Result<bool, AppError> {
        if self.has_inbound_origin.load(Ordering::Relaxed) {
            return Ok(true);
        }
        let present: bool = sqlx::query_scalar(&sql(
            "SELECT EXISTS(SELECT 1 FROM information_schema.COLUMNS
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{prefix}message'
             AND COLUMN_NAME = 'inbound_origin')",
        ))
        .fetch_one(&self.database)
        .await
        .map_err(storage_error)?;
        if present {
            self.has_inbound_origin.store(true, Ordering::Relaxed);
        }
        Ok(present)
    }

    /// Loads the messages `filter` selects, newest first, with their recipients.
    /// `filter` is a condition on `m` and binds `value`.
    async fn load(&self, filter: &str, value: i64) -> Result<Vec<StoredMessage>, AppError> {
        // A message without an account keeps its address in `sender_email`;
        // one with an account shows the account's current email.
        let origin_column = if self.supports_inbound_origin().await? {
            "CAST(m.inbound_origin AS CHAR)"
        } else {
            "NULL"
        };
        let rows: Vec<MessageRow> = sqlx::query_as(&sql(&format!(
            "SELECT m.id, m.sender_id, COALESCE(s.email, m.sender_email), m.subject, m.body,
                    DATE_FORMAT(m.sent_at, '%Y-%m-%d %H:%i:%s'), r.user_id, u.email,
                    DATE_FORMAT(r.read_at, '%Y-%m-%d %H:%i:%s'), {origin_column}, m.sender_email IS NOT NULL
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
        for (
            id,
            sender_id,
            from,
            subject,
            body,
            sent_at,
            user_id,
            email,
            read_at,
            inbound_origin,
            saved_sender_email,
        ) in rows
        {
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
                    inbound_origin: match inbound_origin.as_deref() {
                        Some("verified") => Some(InboundOrigin::Verified),
                        Some("unverified") => Some(InboundOrigin::Unverified),
                        Some("unverified_identity") => Some(InboundOrigin::UnverifiedIdentity),
                        _ if saved_sender_email => Some(InboundOrigin::Unknown),
                        _ => None,
                    },
                    to: vec![recipient],
                    subject,
                    body,
                    sent_at: parse_time(&sent_at.unwrap_or_default())?,
                    attachments: Vec::new(),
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
    Option<String>,
    bool,
);

impl MessageRepo for MariaDbMessages {
    async fn insert(
        &self,
        sender: Sender,
        recipients: Vec<Recipient>,
        message: NewMessage,
        attachments: Vec<NewAttachment>,
        sent_at: DateTime<Utc>,
    ) -> Result<StoredMessage, AppError> {
        // `sent_at` is a DATETIME: keep what is returned equal to what is stored.
        let sent_at = sent_at.trunc_subsecs(0);
        // The table keeps an address only for a sender without an account.
        let sender_email = sender.id.is_none().then_some(sender.email.as_str());
        let has_origin = self.supports_inbound_origin().await?;
        let statement = if has_origin {
            "INSERT INTO {prefix}message (sender_id, sender_email, subject, body, status, sent_at, inbound_origin)
             VALUES (?, ?, ?, ?, 'sent', ?, ?)"
        } else {
            "INSERT INTO {prefix}message (sender_id, sender_email, subject, body, status, sent_at)
             VALUES (?, ?, ?, ?, 'sent', ?)"
        };
        let statement = sql(statement);
        let mut query = sqlx::query(&statement)
            .bind(sender.id)
            .bind(sender_email)
            .bind(&message.subject)
            .bind(&message.body)
            .bind(format_time(sent_at));
        if has_origin {
            query = query.bind(match sender.inbound_origin {
                Some(InboundOrigin::Verified) => Some("verified"),
                Some(InboundOrigin::Unverified) => Some("unverified"),
                Some(InboundOrigin::UnverifiedIdentity) => Some("unverified_identity"),
                _ => None,
            });
        }
        let mut tx = self.database.begin().await.map_err(storage_error)?;
        let id = query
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
        let mut stored = Vec::with_capacity(attachments.len());
        for file in attachments {
            let attachment = sqlx::query(&sql(
                "INSERT INTO {prefix}message_attachment (message_id, name, file_path, mime_type, size_bytes)
                 VALUES (?, ?, ?, ?, ?)",
            ))
            .bind(id)
            .bind(&file.name)
            .bind(&file.key)
            .bind(&file.mime_type)
            .bind(file.size_bytes)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?
            .last_insert_id();
            stored.push(StoredAttachment {
                id: attachment,
                name: file.name,
                mime_type: file.mime_type,
                size_bytes: file.size_bytes,
                key: file.key,
            });
        }
        tx.commit().await.map_err(storage_error)?;
        Ok(StoredMessage {
            id,
            sender_id: sender.id,
            from: sender.email,
            inbound_origin: sender.inbound_origin,
            to: recipients,
            subject: message.subject,
            body: message.body,
            sent_at,
            attachments: stored,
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
        let Some(mut message) = self.load("m.id = ?", id).await?.pop() else {
            return Ok(None);
        };
        let rows: Vec<(i64, String, String, String, i64)> = sqlx::query_as(&sql(
            "SELECT id, name, mime_type, file_path, size_bytes FROM {prefix}message_attachment
             WHERE message_id = ? ORDER BY id",
        ))
        .bind(id)
        .fetch_all(&self.database)
        .await
        .map_err(storage_error)?;
        for (id, name, mime_type, key, size) in rows {
            let invalid = |_| AppError::Internal("Invalid stored attachment".into());
            message.attachments.push(StoredAttachment {
                id: u64::try_from(id).map_err(invalid)?,
                name,
                mime_type,
                size_bytes: u64::try_from(size).map_err(invalid)?,
                key,
            });
        }
        Ok(Some(message))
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
