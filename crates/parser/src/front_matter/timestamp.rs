//! Dates and times, as Python's `datetime` module checks and writes them.

use std::fmt::{self, Write as _};
use std::sync::LazyLock;

use regex::Regex;

/// `SafeConstructor.timestamp_regexp` of `PyYAML`.
static TIMESTAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^([0-9]{4}) -([0-9][0-9]?) -([0-9][0-9]?)
        (?:(?:[Tt]|[\ \t]+)
        ([0-9][0-9]?) :([0-9][0-9]) :([0-9][0-9])
        (?:\.([0-9]*))?
        (?:[\ \t]*(Z|([-+])([0-9][0-9]?) (?::([0-9][0-9]))?))?)?$",
    )
    .expect("the timestamp pattern is valid")
});

/// A day that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Date {
    year: u32,
    month: u32,
    day: u32,
}

/// A time of a day that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DateTime {
    date: Date,
    hour: u32,
    minute: u32,
    second: u32,
    microsecond: u32,
    /// How many minutes it is ahead of UTC, if that is said.
    offset: Option<i32>,
}

/// What a timestamp is: with or without a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Timestamp {
    Date(Date),
    DateTime(DateTime),
}

/// Reads `text` as `construct_yaml_timestamp` does. `None` for a day or a time
/// there is not, such as 2021-99-99.
pub(super) fn read_timestamp(text: &str) -> Option<Timestamp> {
    let found = TIMESTAMP.captures(text)?;
    let number = |group: usize| found.get(group)?.as_str().parse::<u32>().ok();
    let date = Date::new(number(1)?, number(2)?, number(3)?)?;
    let Some(hour) = number(4) else {
        return Some(Timestamp::Date(date));
    };
    let (minute, second) = (number(5)?, number(6)?);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let digits = found.get(7).map_or("", |digits| digits.as_str());
    let microsecond = format!("{digits:0<6}")[..6].parse().ok()?;
    let offset = match (found.get(8), found.get(9)) {
        (Some(_), Some(sign)) => {
            let ahead = i32::try_from(number(10)? * 60 + number(11).unwrap_or(0)).ok()?;
            // Python has no zone a day away.
            if ahead >= 24 * 60 {
                return None;
            }
            Some(if sign.as_str() == "-" { -ahead } else { ahead })
        }
        (Some(_), None) => Some(0),
        (None, _) => None,
    };
    Some(Timestamp::DateTime(DateTime {
        date,
        hour,
        minute,
        second,
        microsecond,
        offset,
    }))
}

impl Date {
    /// The day, if there is one.
    fn new(year: u32, month: u32, day: u32) -> Option<Self> {
        let is_leap =
            year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
        let days = match month {
            2 if is_leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        let exists = year >= 1 && (1..=days).contains(&day);
        exists.then_some(Self { year, month, day })
    }
}

/// `date.isoformat()`, which is `str(date)` too.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl DateTime {
    /// `datetime.isoformat(separator)`; `str(datetime)` has a space there.
    pub(super) fn iso_format(&self, separator: char) -> String {
        let Self {
            date,
            hour,
            minute,
            second,
            microsecond,
            offset,
        } = self;
        let mut text = format!("{date}{separator}{hour:02}:{minute:02}:{second:02}");
        if *microsecond != 0 {
            let _ = write!(text, ".{microsecond:06}");
        }
        if let Some(offset) = offset {
            let sign = if *offset < 0 { '-' } else { '+' };
            let ahead = offset.abs();
            let _ = write!(text, "{sign}{:02}:{:02}", ahead / 60, ahead % 60);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as Python writes it.
    fn written(text: &str) -> Option<String> {
        read_timestamp(text).map(|timestamp| match timestamp {
            Timestamp::Date(date) => date.to_string(),
            Timestamp::DateTime(time) => time.iso_format(' '),
        })
    }

    #[test]
    fn test_read_timestamp_reads_what_python_writes() {
        // Given — what Python 3 and PyYAML make of each
        let cases = [
            ("2020-01-02", "2020-01-02"),
            ("2020-1-2 3:04:05", "2020-01-02 03:04:05"),
            ("2020-01-02T03:04:05Z", "2020-01-02 03:04:05+00:00"),
            (
                "2020-01-02 03:04:05.1 -5:30",
                "2020-01-02 03:04:05.100000-05:30",
            ),
            (
                "2020-01-02t03:04:05.12345678+7",
                "2020-01-02 03:04:05.123456+07:00",
            ),
            ("2020-01-02 03:04:05. -00:00", "2020-01-02 03:04:05+00:00"),
            ("2024-02-29", "2024-02-29"),
            ("2000-02-29", "2000-02-29"),
        ];

        for (text, expected) in cases {
            // When / Then
            assert_eq!(written(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn test_read_timestamp_refuses_a_day_or_time_there_is_not() {
        // Given
        let texts = [
            "2021-99-99",
            "2021-00-01",
            "2021-02-29",
            "1900-02-29",
            "2021-04-31",
            "0000-01-01",
            "2021-01-01 24:00:00",
            "2021-01-01 00:60:00",
            "2021-01-01 00:00:60",
            "2021-01-01 00:00:00+24",
            "x",
        ];

        for text in texts {
            // When / Then
            assert_eq!(written(text), None, "{text}");
        }
    }

    #[test]
    fn test_iso_format_takes_the_separator() {
        // Given
        let Some(Timestamp::DateTime(time)) = read_timestamp("2020-01-02 03:04:05") else {
            panic!("a time");
        };

        // When / Then
        assert_eq!(time.iso_format('T'), "2020-01-02T03:04:05");
    }
}
