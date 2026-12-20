//! Opening hours travel as a text such as `Mon-Fri 9:00-20:00, Sat 10:00-14:00`
//! and are stored as one row per day and time range.

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MIDNIGHT: u16 = 24 * 60;

/// Times are minutes since the start of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Slot {
    /// 1 is Monday and 7 is Sunday, as in the database.
    pub(crate) weekday: u8,
    pub(crate) opens: u16,
    pub(crate) closes: u16,
}

/// Returns nothing if the text has another format or two ranges overlap.
pub(crate) fn parse(text: &str) -> Option<Vec<Slot>> {
    let mut slots = Vec::new();
    for part in text.split(',') {
        let (days, range) = part.trim().split_once(' ')?;
        let (first, last) = days.split_once('-').unwrap_or((days, days));
        let (opens, closes) = range.trim().split_once('-')?;
        let (first, last) = (weekday(first)?, weekday(last)?);
        let (opens, closes) = (minutes(opens)?, minutes(closes)?);
        if first > last || opens >= closes {
            return None;
        }
        slots.extend((first..=last).map(|weekday| Slot {
            weekday,
            opens,
            closes,
        }));
    }
    slots.sort_unstable();
    let overlap = slots
        .windows(2)
        .any(|pair| pair[0].weekday == pair[1].weekday && pair[1].opens < pair[0].closes);
    (!overlap).then_some(slots)
}

/// Joins consecutive days with the same range. Expects the slots in order.
pub(crate) fn display(slots: &[Slot]) -> String {
    let mut runs: Vec<(Slot, u8)> = Vec::new();
    for slot in slots {
        match runs.iter_mut().find(|(first, last)| {
            (first.opens, first.closes, *last + 1) == (slot.opens, slot.closes, slot.weekday)
        }) {
            Some((_, last)) => *last = slot.weekday,
            None => runs.push((*slot, slot.weekday)),
        }
    }
    runs.into_iter()
        .map(|(first, last)| {
            let mut days = day_name(first.weekday).to_owned();
            if last > first.weekday {
                days = format!("{days}-{}", day_name(last));
            }
            format!("{days} {}-{}", clock(first.opens), clock(first.closes))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reads `weekday opens closes` rows joined by commas, as the query returns them.
pub(crate) fn from_rows(rows: &str) -> Option<Vec<Slot>> {
    rows.split(',')
        .map(|row| {
            let mut values = row.split(' ');
            let slot = Slot {
                weekday: values.next()?.parse().ok()?,
                opens: values.next()?.parse().ok()?,
                closes: values.next()?.parse().ok()?,
            };
            (1..=7).contains(&slot.weekday).then_some(slot)
        })
        .collect()
}

pub(crate) fn clock(minutes: u16) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

fn day_name(weekday: u8) -> &'static str {
    DAYS[usize::from(weekday) - 1]
}

fn weekday(name: &str) -> Option<u8> {
    let index = DAYS.iter().position(|day| *day == name)?;
    u8::try_from(index + 1).ok()
}

fn minutes(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    let digits = |value: &str| value.bytes().all(|byte| byte.is_ascii_digit());
    if !(1..=2).contains(&hours.len()) || minutes.len() != 2 || !digits(hours) || !digits(minutes) {
        return None;
    }
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    let total = hours * 60 + minutes;
    (minutes < 60 && total <= MIDNIGHT).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::{display, from_rows, parse};

    #[test]
    fn joins_days_and_keeps_split_shifts() {
        for text in [
            "Mon-Fri 9:00-20:00, Sat 10:00-14:00",
            "Mon-Sat 8:30-14:00, Mon-Sat 17:00-21:00",
            "Mon 9:00-14:00, Wed 9:00-14:00",
            "Sun 0:00-24:00",
        ] {
            assert_eq!(display(&parse(text).unwrap()), text);
        }
        assert_eq!(
            display(&parse("Sat 10:00-14:00,Mon 09:00-20:00, Tue 9:00-20:00").unwrap()),
            "Mon-Tue 9:00-20:00, Sat 10:00-14:00"
        );
        assert_eq!(
            display(&from_rows("1 540 1200,2 540 1200,6 600 840").unwrap()),
            "Mon-Tue 9:00-20:00, Sat 10:00-14:00"
        );
    }

    #[test]
    fn rejects_other_formats_and_overlaps() {
        for text in [
            "",
            "9:00-17:00",
            "L-V 9:00-20:00",
            "Fri-Mon 9:00-20:00",
            "Mon 20:00-9:00",
            "Mon 9:00-9:00",
            "Mon 9:60-10:00",
            "Mon 9:00-24:01",
            "Mon +9:00-10:00",
            "Mon 9-10",
            "Mon 9:00-14:00,",
            "Mon-Fri 9:00-14:00, Wed 13:00-18:00",
        ] {
            assert!(parse(text).is_none(), "{text}");
        }
    }
}
