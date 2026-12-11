//! Internal mail between employees (COM-01).
//!
//! Request and response bodies of `/api/v1/messages`, and the rules that do
//! not depend on storage. Field names are in English, like ADR 0003.

use chrono::{DateTime, SecondsFormat, Utc};
use chrono_tz::Europe::Madrid;
use serde::{Deserialize, Serialize, Serializer};

/// The `subject` column is `VARCHAR(200)` in the data model.
pub const MAX_SUBJECT_CHARS: usize = 200;
/// Keeps one message well under the request size limit while allowing long
/// internal notes.
pub const MAX_BODY_CHARS: usize = 20_000;
/// More than this is a mailing list, which internal mail is not.
pub const MAX_RECIPIENTS: usize = 50;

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

/// One message as a list shows it, without the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: u64,
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    #[serde(serialize_with = "serialize_madrid")]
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
}

/// Body of `PATCH /api/v1/messages/{id}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageUpdate {
    pub read: bool,
}

/// Formats a time as the specification asks for every API date: ISO 8601,
/// seconds precision, with the Madrid offset (`+01:00` or `+02:00`).
pub fn to_madrid_string(time: DateTime<Utc>) -> String {
    time.with_timezone(&Madrid)
        .fixed_offset()
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn serialize_madrid<S: Serializer>(time: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&to_madrid_string(*time))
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
    fn dates_use_the_madrid_offset_in_winter_and_summer() {
        let winter = Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap();
        let summer = Utc.with_ymd_and_hms(2026, 7, 1, 10, 46, 0).unwrap();

        assert_eq!(to_madrid_string(winter), "2026-12-11T11:46:00+01:00");
        assert_eq!(to_madrid_string(summer), "2026-07-01T12:46:00+02:00");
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
            },
            body: "Can you collect it today?".to_owned(),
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
                "body": "Can you collect it today?"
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
        };

        assert!(
            serde_json::to_value(&summary)
                .unwrap()
                .get("read")
                .is_none()
        );
    }
}
