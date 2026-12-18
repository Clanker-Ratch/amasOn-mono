//! Date format shared by every API and WebSocket message.
//!
//! The specification fixes it as ISO 8601 with seconds precision and the
//! Europe/Madrid offset, for example `2026-12-11T11:46:00+01:00` in winter
//! and `+02:00` in summer. Values are kept as UTC inside the code, so only
//! the wire format depends on the zone.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, SecondsFormat, Utc};
use chrono_tz::Europe::Madrid;
use serde::{Deserialize, Deserializer, Serializer};

/// Formats an instant in Madrid time, without fractions of a second.
pub fn to_madrid_string(value: &DateTime<Utc>) -> String {
    value
        .with_timezone(&Madrid)
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// Formats a MariaDB timestamp read as UTC using the API's Madrid offset.
pub fn database_to_madrid(value: &str) -> Result<String, chrono::ParseError> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
        .map(|instant| to_madrid_string(&instant.and_utc()))
}

/// The calendar day of an instant in Madrid: what "today" means for a route,
/// also between midnight in Madrid and midnight in UTC.
pub fn madrid_date(value: &DateTime<Utc>) -> NaiveDate {
    value.with_timezone(&Madrid).date_naive()
}

/// The instant a Madrid wall-clock time is on a day. `None` for a time that
/// does not exist that day (the hour skipped when the clocks go forward).
pub fn madrid_to_utc(date: NaiveDate, time: NaiveTime) -> Option<DateTime<Utc>> {
    date.and_time(time)
        .and_local_timezone(Madrid)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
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
    fn a_madrid_time_becomes_the_matching_instant() {
        let time = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let winter = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let summer = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        assert_eq!(
            madrid_to_utc(winter, time),
            Some(Utc.with_ymd_and_hms(2026, 12, 18, 8, 0, 0).unwrap())
        );
        assert_eq!(
            madrid_to_utc(summer, time),
            Some(Utc.with_ymd_and_hms(2026, 7, 1, 7, 0, 0).unwrap())
        );
    }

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

    #[test]
    fn the_day_changes_at_midnight_in_madrid() {
        let before = Utc.with_ymd_and_hms(2026, 12, 15, 22, 59, 59).unwrap();
        let after = Utc.with_ymd_and_hms(2026, 12, 15, 23, 0, 0).unwrap();
        assert_eq!(madrid_date(&before).to_string(), "2026-12-15");
        assert_eq!(madrid_date(&after).to_string(), "2026-12-16");
    }
}
