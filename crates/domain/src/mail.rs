//! Internal mail between employees (COM-01).
//!
//! Request and response bodies of `/api/v1/messages`, and the rules that do
//! not depend on storage. Field names are in English, like ADR 0003.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The `subject` column is `VARCHAR(200)` in the data model.
pub const MAX_SUBJECT_CHARS: usize = 200;
/// Keeps one message well under the request size limit while allowing long
/// internal notes.
pub const MAX_BODY_CHARS: usize = 20_000;
/// More than this is a mailing list, which internal mail is not.
pub const MAX_RECIPIENTS: usize = 50;

/// Most files one message carries (COM-09).
pub const MAX_ATTACHMENTS: usize = 5;
/// Largest attachment: the same 10 MiB as an uploaded document.
pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
/// Largest sum of a message's attachments. Base64 makes it about 20 MB in
/// SMTP, under the 25 MB Gmail accepts.
pub const MAX_ATTACHMENTS_TOTAL_BYTES: usize = 15 * 1024 * 1024;

/// Media types an attachment may have, with the file extensions that stand
/// for each when the client only says `application/octet-stream`.
const ATTACHMENT_TYPES: &[(&str, &[&str])] = &[
    ("application/pdf", &["pdf"]),
    ("image/png", &["png"]),
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/gif", &["gif"]),
    ("image/webp", &["webp"]),
    ("text/plain", &["txt"]),
    ("text/csv", &["csv"]),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        &["docx"],
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        &["xlsx"],
    ),
    ("application/vnd.oasis.opendocument.text", &["odt"]),
    ("application/vnd.oasis.opendocument.spreadsheet", &["ods"]),
];

/// The accepted media type of a file, or `None` if it is not allowed.
/// A generic or missing type is decided by the file's extension.
pub fn attachment_type(declared: &str, file_name: &str) -> Option<&'static str> {
    let declared = declared
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if let Some((mime, _)) = ATTACHMENT_TYPES.iter().find(|(mime, _)| *mime == declared) {
        return Some(mime);
    }
    if !declared.is_empty() && declared != "application/octet-stream" {
        return None;
    }
    let extension = file_name.rsplit_once('.')?.1.to_ascii_lowercase();
    ATTACHMENT_TYPES
        .iter()
        .find(|(_, extensions)| extensions.contains(&extension.as_str()))
        .map(|(mime, _)| *mime)
}

/// The file name to store: without any folder the client sent, trimmed, and
/// within the `VARCHAR(255)` of `message_attachment.name`.
pub fn attachment_name(raw: &str) -> Option<String> {
    let name = raw.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    (!name.is_empty() && name.chars().count() <= 255 && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

/// One file of a message, as `GET /api/v1/messages/{id}` lists it. The bytes
/// are at `/api/v1/messages/{id}/attachments/{attachment id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub id: u64,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: u64,
}

/// Body of `POST /api/v1/messages`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMessage {
    /// Corporate email addresses of the recipients.
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
}

/// Why a new message was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidMessage {
    NoRecipients,
    TooManyRecipients,
    Subject,
    Body,
}

impl std::fmt::Display for InvalidMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoRecipients => "to must have at least one recipient",
            Self::TooManyRecipients => "to must have at most 50 recipients",
            Self::Subject => "subject must have between 1 and 200 characters",
            Self::Body => "body must have between 1 and 20000 characters",
        })
    }
}

impl std::error::Error for InvalidMessage {}

impl NewMessage {
    /// Trims the fields, lowercases and deduplicates the recipients, and
    /// checks the limits. Whether each recipient exists is checked by the API.
    pub fn normalize(self) -> Result<Self, InvalidMessage> {
        let mut to: Vec<String> = Vec::with_capacity(self.to.len());
        for address in self.to {
            let address = address.trim().to_lowercase();
            if !address.is_empty() && !to.contains(&address) {
                to.push(address);
            }
        }
        if to.is_empty() {
            return Err(InvalidMessage::NoRecipients);
        }
        if to.len() > MAX_RECIPIENTS {
            return Err(InvalidMessage::TooManyRecipients);
        }

        let subject = self.subject.trim().to_owned();
        if subject.is_empty() || subject.chars().count() > MAX_SUBJECT_CHARS {
            return Err(InvalidMessage::Subject);
        }
        // The body keeps its own spacing; it only has to contain something.
        if self.body.trim().is_empty() || self.body.chars().count() > MAX_BODY_CHARS {
            return Err(InvalidMessage::Body);
        }

        Ok(Self {
            to,
            subject,
            body: self.body,
        })
    }
}

/// The two folders of the mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    #[default]
    Inbox,
    Sent,
}

/// The stored IMAP verdict. Its absence means the message was sent in amaSón.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboundOrigin {
    Verified,
    Unverified,
    UnverifiedIdentity,
    /// External mail imported before the authentication verdict was stored.
    Unknown,
}

/// One message as a list shows it, without the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: u64,
    pub from: String,
    pub to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbound_origin: Option<InboundOrigin>,
    pub subject: String,
    #[serde(with = "crate::time::madrid")]
    pub sent_at: DateTime<Utc>,
    /// Whether the caller has read it. Only present when the caller is a
    /// recipient: a sender has nothing to read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<bool>,
}

/// One message with its body, as `GET /api/v1/messages/{id}` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    #[serde(flatten)]
    pub summary: MessageSummary,
    pub body: String,
    pub attachments: Vec<Attachment>,
}

/// Body of `PATCH /api/v1/messages/{id}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageUpdate {
    pub read: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn new_message(to: &[&str], subject: &str, body: &str) -> NewMessage {
        NewMessage {
            to: to.iter().map(|address| (*address).to_owned()).collect(),
            subject: subject.to_owned(),
            body: body.to_owned(),
        }
    }

    #[test]
    fn normalize_cleans_recipients_and_subject() {
        let message = new_message(
            &[
                " Sales@amason.com ",
                "sales@amason.com",
                "",
                "logistics@amason.com",
            ],
            "  Weekly meeting ",
            "See you at 10.\n",
        )
        .normalize()
        .unwrap();

        assert_eq!(message.to, ["sales@amason.com", "logistics@amason.com"]);
        assert_eq!(message.subject, "Weekly meeting");
        assert_eq!(message.body, "See you at 10.\n");
    }

    #[test]
    fn normalize_rejects_out_of_range_fields() {
        let to = ["sales@amason.com"];
        assert_eq!(
            new_message(&[" "], "Hi", "Body").normalize(),
            Err(InvalidMessage::NoRecipients)
        );
        let many: Vec<String> = (0..=MAX_RECIPIENTS)
            .map(|n| format!("user{n}@amason.com"))
            .collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(
            new_message(&many, "Hi", "Body").normalize(),
            Err(InvalidMessage::TooManyRecipients)
        );
        assert_eq!(
            new_message(&to, "  ", "Body").normalize(),
            Err(InvalidMessage::Subject)
        );
        assert_eq!(
            new_message(&to, &"a".repeat(MAX_SUBJECT_CHARS + 1), "Body").normalize(),
            Err(InvalidMessage::Subject)
        );
        assert_eq!(
            new_message(&to, "Hi", " \n").normalize(),
            Err(InvalidMessage::Body)
        );
        assert_eq!(
            new_message(&to, "Hi", &"a".repeat(MAX_BODY_CHARS + 1)).normalize(),
            Err(InvalidMessage::Body)
        );
    }

    #[test]
    fn message_uses_the_agreed_wire_format() {
        let message = Message {
            summary: MessageSummary {
                id: 7,
                from: "sales@amason.com".to_owned(),
                to: vec!["logistics@amason.com".to_owned()],
                subject: "Pickup".to_owned(),
                sent_at: Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap(),
                read: Some(false),
                inbound_origin: None,
            },
            body: "Can you collect it today?".to_owned(),
            attachments: vec![Attachment {
                id: 3,
                name: "label.pdf".to_owned(),
                mime_type: "application/pdf".to_owned(),
                size_bytes: 1200,
            }],
        };

        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            json!({
                "id": 7,
                "from": "sales@amason.com",
                "to": ["logistics@amason.com"],
                "subject": "Pickup",
                "sent_at": "2026-12-11T11:46:00+01:00",
                "read": false,
                "body": "Can you collect it today?",
                "attachments": [
                    {"id": 3, "name": "label.pdf", "mime_type": "application/pdf", "size_bytes": 1200}
                ]
            })
        );
    }

    #[test]
    fn sender_view_has_no_read_flag() {
        let summary = MessageSummary {
            id: 1,
            from: "sales@amason.com".to_owned(),
            to: vec![],
            subject: "Hi".to_owned(),
            sent_at: Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap(),
            read: None,
            inbound_origin: None,
        };

        assert!(
            serde_json::to_value(&summary)
                .unwrap()
                .get("read")
                .is_none()
        );
    }

    #[test]
    fn only_listed_attachment_types_are_accepted() {
        assert_eq!(
            attachment_type("application/pdf", "a.pdf"),
            Some("application/pdf")
        );
        assert_eq!(attachment_type("Image/PNG; x=1", "a"), Some("image/png"));
        // A generic type is decided by the extension.
        assert_eq!(
            attachment_type("application/octet-stream", "Sheet.XLSX"),
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        );
        assert_eq!(attachment_type("", "photo.jpg"), Some("image/jpeg"));
        assert_eq!(
            attachment_type("application/octet-stream", "setup.exe"),
            None
        );
        assert_eq!(
            attachment_type("application/octet-stream", "noextension"),
            None
        );
        // A declared type that is not allowed is not rescued by the name.
        assert_eq!(attachment_type("text/html", "page.pdf"), None);
        assert_eq!(attachment_type("application/zip", "files.zip"), None);
    }

    #[test]
    fn attachment_names_lose_folders_and_bad_characters() {
        assert_eq!(
            attachment_name("C:\\docs\\offer.pdf").as_deref(),
            Some("offer.pdf")
        );
        assert_eq!(
            attachment_name("../../etc/passwd ").as_deref(),
            Some("passwd")
        );
        assert_eq!(attachment_name("  "), None);
        assert_eq!(attachment_name("bad\nname.pdf"), None);
        assert_eq!(attachment_name(&"a".repeat(256)), None);
    }
}
