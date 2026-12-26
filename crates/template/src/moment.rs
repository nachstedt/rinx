//! A date in an expression, as Python's `date` and `datetime` are there.

use std::fmt::{self, Write as _};
use std::sync::Arc;

use minijinja::value::{Object, ObjectRepr, from_args};
use minijinja::{Error, ErrorKind, State, Value};

/// A day that exists, and a time of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// From 1 on.
    pub year: u32,
    /// From 1 to 12.
    pub month: u32,
    /// From 1 on.
    pub day: u32,
    /// The time, for a `datetime`.
    pub time: Option<TimeOfDay>,
}

/// A time of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeOfDay {
    /// From 0 to 23.
    pub hour: u32,
    /// From 0 to 59.
    pub minute: u32,
    /// From 0 to 59.
    pub second: u32,
    /// From 0 to 999999.
    pub microsecond: u32,
    /// How many minutes it is ahead of UTC, if that is said.
    pub offset: Option<i32>,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// How many days stand before each month in a year without a leap day.
const DAYS_BEFORE: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

impl Moment {
    /// The number of the day in its year, from 1 on.
    fn day_of_year(self) -> u32 {
        let year = self.year;
        let is_leap =
            year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
        self.month_index_of(DAYS_BEFORE) + self.day + u32::from(is_leap && self.month > 2)
    }

    /// The one of `of_months` that is for its month.
    fn month_index_of<T: Copy + Default>(self, of_months: [T; 12]) -> T {
        let index = (self.month as usize).wrapping_sub(1);
        of_months.get(index).copied().unwrap_or_default()
    }

    /// The day of the week: 0 for Monday.
    fn weekday(self) -> u32 {
        // Day 1 of year 1 was a Monday.
        let years = self.year.saturating_sub(1);
        (years + years / 4 - years / 100 + years / 400 + self.day_of_year() + 6) % 7
    }

    /// `isoformat(separator)`; `str()` has a space there.
    #[must_use]
    pub fn iso_format(self, separator: char) -> String {
        let Self {
            year, month, day, ..
        } = self;
        let mut text = format!("{year:04}-{month:02}-{day:02}");
        let Some(time) = self.time else {
            return text;
        };
        let TimeOfDay {
            hour,
            minute,
            second,
            microsecond,
            offset,
        } = time;
        let _ = write!(text, "{separator}{hour:02}:{minute:02}:{second:02}");
        if microsecond != 0 {
            let _ = write!(text, ".{microsecond:06}");
        }
        if let Some(offset) = offset {
            text.push_str(&offset_text(offset, ":"));
        }
        text
    }

    /// `strftime(format)`, in English. `Err` holds a directive that is not
    /// known: those that depend on the language or the machine are not.
    fn strftime(self, format: &str) -> Result<String, String> {
        let time = self.time.unwrap_or(TimeOfDay {
            hour: 0,
            minute: 0,
            second: 0,
            microsecond: 0,
            offset: None,
        });
        let half = if time.hour < 12 { "AM" } else { "PM" };
        let hour = (time.hour + 11) % 12 + 1;
        let month = self.month_index_of(MONTHS);
        let weekday = WEEKDAYS[self.weekday() as usize % WEEKDAYS.len()];
        let mut text = String::new();
        let mut characters = format.chars();
        while let Some(character) = characters.next() {
            if character != '%' {
                text.push(character);
                continue;
            }
            let mut directive = characters.next();
            // glibc's way to leave out the zeros in front.
            let is_bare = directive == Some('-');
            if is_bare {
                directive = characters.next();
            }
            let (number, width) = match directive {
                Some('d') => (self.day, 2),
                Some('m') => (self.month, 2),
                Some('y') => (self.year % 100, 2),
                Some('Y') => (self.year, 0),
                Some('H') => (time.hour, 2),
                Some('I') => (hour, 2),
                Some('M') => (time.minute, 2),
                Some('S') => (time.second, 2),
                Some('f') => (time.microsecond, 6),
                Some('j') => (self.day_of_year(), 3),
                Some('u') => (self.weekday() + 1, 0),
                Some('w') => ((self.weekday() + 1) % 7, 0),
                other => {
                    let word = match other.filter(|_| !is_bare) {
                        Some('a') => &weekday[..3],
                        Some('A') => weekday,
                        Some('b') => &month[..3],
                        Some('B') => month,
                        Some('p') => half,
                        Some('z') => &time
                            .offset
                            .map(|it| offset_text(it, ""))
                            .unwrap_or_default(),
                        Some('F') => &format!("{:04}-{:02}-{:02}", self.year, self.month, self.day),
                        Some('T') => {
                            &format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second)
                        }
                        Some('%') => "%",
                        _ => {
                            let bare = if is_bare { "-" } else { "" };
                            let directive = other.map(String::from).unwrap_or_default();
                            return Err(format!("%{bare}{directive}"));
                        }
                    };
                    text.push_str(word);
                    continue;
                }
            };
            let width = if is_bare { 0 } else { width };
            let _ = write!(text, "{number:0width$}");
        }
        Ok(text)
    }
}

/// `offset`, in minutes, as hours and minutes with `separator` between them.
fn offset_text(offset: i32, separator: &str) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let ahead = offset.abs();
    format!("{sign}{:02}{separator}{:02}", ahead / 60, ahead % 60)
}

impl Object for Moment {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let time = |part: fn(TimeOfDay) -> u32| self.time.map(part).map(Value::from);
        match key.as_str()? {
            "year" => Some(self.year.into()),
            "month" => Some(self.month.into()),
            "day" => Some(self.day.into()),
            "hour" => time(|time| time.hour),
            "minute" => time(|time| time.minute),
            "second" => time(|time| time.second),
            "microsecond" => time(|time| time.microsecond),
            _ => None,
        }
    }

    fn call_method(
        self: &Arc<Self>,
        _: &mut State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        let refused = |message: String| Error::new(ErrorKind::InvalidOperation, message);
        match method {
            "strftime" => {
                let (format,): (&str,) = from_args(args)?;
                let text = self.strftime(format).map_err(|directive| {
                    refused(format!("rinx does not support '{directive}' in strftime"))
                })?;
                Ok(text.into())
            }
            "isoformat" => {
                let () = from_args(args)?;
                Ok(self.iso_format('T').into())
            }
            "weekday" => {
                let () = from_args(args)?;
                Ok(self.weekday().into())
            }
            "isoweekday" => {
                let () = from_args(args)?;
                Ok((self.weekday() + 1).into())
            }
            _ => Err(Error::new(
                ErrorKind::UnknownMethod,
                format!("rinx does not have the method '{method}' of a date"),
            )),
        }
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.iso_format(' '))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn day(year: u32, month: u32, day: u32) -> Moment {
        Moment {
            year,
            month,
            day,
            time: None,
        }
    }

    const EVENING: Moment = Moment {
        time: Some(TimeOfDay {
            hour: 21,
            minute: 5,
            second: 9,
            microsecond: 1500,
            offset: Some(-90),
        }),
        ..day(2024, 12, 1)
    };

    #[test]
    fn test_weekday_and_day_of_year_know_leap_years() {
        for (moment, weekday, number) in [
            (day(1, 1, 1), 0, 1),
            (day(2000, 2, 29), 1, 60),
            (day(2000, 3, 1), 2, 61),
            (day(1900, 3, 1), 3, 60),
            (day(2024, 12, 31), 1, 366),
            (day(2025, 12, 25), 3, 359),
        ] {
            // Given / When / Then
            assert_eq!(moment.weekday(), weekday, "{moment:?}");
            assert_eq!(moment.day_of_year(), number, "{moment:?}");
        }
    }

    #[test]
    fn test_iso_format_has_the_time_of_a_datetime() {
        assert_eq!(day(20, 1, 2).iso_format(' '), "0020-01-02");
        assert_eq!(EVENING.iso_format('T'), "2024-12-01T21:05:09.001500-01:30");
    }

    #[test]
    fn test_strftime_reads_the_directives_of_every_platform() {
        for (moment, format, expected) in [
            (day(2020, 1, 1), "%b %d, %Y", "Jan 01, 2020"),
            (
                day(2020, 1, 2),
                "%A %a %B %-d %j %u %w",
                "Thursday Thu January 2 002 4 4",
            ),
            (
                EVENING,
                "%F %T %I:%M %p.%f %z %y%%",
                "2024-12-01 21:05:09 09:05 PM.001500 -0130 24%",
            ),
            (day(2020, 1, 1), "%H%I%p|%z|%m", "0012AM||01"),
        ] {
            // Given / When / Then
            assert_eq!(moment.strftime(format).as_deref(), Ok(expected), "{format}");
        }
        for (format, directive) in [("%x", "%x"), ("%-A", "%-A"), ("a%", "%"), ("%é", "%é")] {
            let found = day(2020, 1, 1).strftime(format);
            assert_eq!(found, Err(directive.to_string()));
        }
    }

    #[test]
    fn test_offset_text_has_a_sign() {
        assert_eq!(offset_text(90, ":"), "+01:30");
        assert_eq!(offset_text(-5, ""), "-0005");
    }

    #[test]
    fn test_month_index_of_survives_a_month_there_is_not() {
        assert_eq!(day(2020, 12, 1).month_index_of(DAYS_BEFORE), 334);
        assert_eq!(day(2020, 0, 1).month_index_of(DAYS_BEFORE), 0);
    }

    #[test]
    fn test_an_expression_asks_a_date_as_in_python() {
        // Given
        let environment = minijinja::Environment::new();
        let evaluate = |text: &str| {
            let context = minijinja::context! { d => Value::from_object(EVENING) };
            let expression = environment.compile_expression(text).expect("valid");
            expression.eval(context).map(|value| value.to_string())
        };

        for (text, expected) in [
            ("d", "2024-12-01 21:05:09.001500-01:30"),
            ("d.year ~ d.month ~ d.day", "2024121"),
            ("d.hour ~ d.minute ~ d.second ~ d.microsecond", "21591500"),
            ("d.isoformat()", "2024-12-01T21:05:09.001500-01:30"),
            ("d.weekday() ~ d.isoweekday()", "67"),
            ("d.strftime('%d')", "01"),
        ] {
            // When / Then
            assert_eq!(evaluate(text).expect("a value"), expected, "{text}");
        }
        let refused = |text| evaluate(text).expect_err("refused").to_string();
        assert!(refused("d.strftime('%x')").contains("'%x'"));
        assert!(refused("d.ctime()").contains("'ctime'"));
    }
}
