//! Dates and times, as Python's `datetime` module checks them.

use std::sync::LazyLock;

use regex::Regex;
use rinx_template::{Moment, TimeOfDay};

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

/// Reads `text` as `construct_yaml_timestamp` does. `None` for a day or a time
/// there is not, such as 2021-99-99.
pub(super) fn read_timestamp(text: &str) -> Option<Moment> {
    let found = TIMESTAMP.captures(text)?;
    let number = |group: usize| found.get(group)?.as_str().parse::<u32>().ok();
    let date = day(number(1)?, number(2)?, number(3)?)?;
    let Some(hour) = number(4) else {
        return Some(date);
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
    let time = TimeOfDay {
        hour,
        minute,
        second,
        microsecond,
        offset,
    };
    Some(Moment {
        time: Some(time),
        ..date
    })
}

/// The day of these numbers, if there is one.
fn day(year: u32, month: u32, day: u32) -> Option<Moment> {
    let is_leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let days = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    let exists = year >= 1 && (1..=days).contains(&day);
    exists.then_some(Moment {
        year,
        month,
        day,
        time: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as Python writes it.
    fn written(text: &str) -> Option<String> {
        read_timestamp(text).map(|moment| moment.iso_format(' '))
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
}
