//! Date format shared by every API and WebSocket message.
//!
//! The specification fixes it as ISO 8601 with seconds precision and the
//! Europe/Madrid offset, for example `2026-12-11T11:46:00+01:00` in winter
//! and `+02:00` in summer. Values are kept as UTC inside the code, so only
//! the wire format depends on the zone.

use chrono::{DateTime, SecondsFormat, Utc};
use chrono_tz::Europe::Madrid;
use serde::{Deserialize, Deserializer, Serializer};

/// Formats an instant in Madrid time, without fractions of a second.
pub fn to_madrid_string(value: &DateTime<Utc>) -> String {
    value
        .with_timezone(&Madrid)
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// Serde adapter for `#[serde(with = "domain::time::madrid")]` fields.
pub mod madrid {
    use super::*;

    pub fn serialize<S: Serializer>(
        value: &DateTime<Utc>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&to_madrid_string(value))
    }

    /// Accepts any explicit offset, not only Madrid's: a device that sends UTC
    /// still means the same instant, so rejecting it would only lose data.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<DateTime<Utc>, D::Error> {
        let text = String::deserialize(deserializer)?;
        DateTime::parse_from_rfc3339(&text)
            .map(|value| value.with_timezone(&Utc))
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn winter_uses_plus_one() {
        let value = Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap();
        assert_eq!(to_madrid_string(&value), "2026-12-11T11:46:00+01:00");
    }

    #[test]
    fn summer_uses_plus_two() {
        let value = Utc.with_ymd_and_hms(2026, 7, 1, 10, 46, 0).unwrap();
        assert_eq!(to_madrid_string(&value), "2026-07-01T12:46:00+02:00");
    }

    #[test]
    fn fractions_of_a_second_are_dropped() {
        let value = Utc.with_ymd_and_hms(2026, 12, 11, 10, 46, 0).unwrap()
            + chrono::Duration::milliseconds(750);
        assert_eq!(to_madrid_string(&value), "2026-12-11T11:46:00+01:00");
    }
}
