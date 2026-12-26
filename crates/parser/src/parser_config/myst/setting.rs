//! The value of a setting, whatever file it is written in.

use rinx_template::{Moment, TemplateValue, TimeOfDay};
use toml::Value;
use toml::value::{Datetime, Offset};

/// A value, and its place in the file: a `P`, or `()` for one whose places are
/// not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Setting<P> {
    pub(crate) value: SettingValue<P>,
    pub(crate) place: P,
}

/// What a value is, as far as a setting makes use of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingValue<P> {
    /// None, which only a page can say.
    Null,
    Flag(bool),
    /// A whole number, as it is written in full.
    Number(String),
    Text(String),
    List(Vec<Setting<P>>),
    /// The names in a set.
    Names(Vec<Setting<P>>),
    /// The keys of a mapping, and what an expression has for the value of each:
    /// none when it holds itself.
    Mapping(Vec<(Setting<P>, Option<TemplateValue>)>),
    /// What no setting takes, such as a date.
    Other,
}

impl From<&Value> for Setting<()> {
    fn from(value: &Value) -> Self {
        let value = match value {
            Value::Boolean(flag) => SettingValue::Flag(*flag),
            Value::Integer(number) => SettingValue::Number(number.to_string()),
            Value::String(text) => SettingValue::Text(text.clone()),
            Value::Array(items) => SettingValue::List(items.iter().map(Self::from).collect()),
            Value::Table(table) => {
                let pairs = table.iter().map(|(key, value)| {
                    let key = Self {
                        value: SettingValue::Text(key.clone()),
                        place: (),
                    };
                    (key, Some(template_value(value)))
                });
                SettingValue::Mapping(pairs.collect())
            }
            Value::Float(_) | Value::Datetime(_) => SettingValue::Other,
        };
        Self { value, place: () }
    }
}

/// `value` as an expression has it.
///
/// It goes as deep as the value, which is bounded when it is read.
fn template_value(value: &Value) -> TemplateValue {
    match value {
        Value::Boolean(flag) => (*flag).into(),
        Value::Integer(number) => TemplateValue::integer(&number.to_string()),
        Value::Float(number) => (*number).into(),
        Value::String(text) => text.as_str().into(),
        Value::Datetime(datetime) => moment(datetime).map_or_else(
            // A time of no day, which YAML does not have either.
            || datetime.to_string().as_str().into(),
            TemplateValue::from,
        ),
        Value::Array(items) => TemplateValue::list(items.iter().map(template_value).collect()),
        Value::Table(table) => {
            let pairs = table.iter();
            let pairs = pairs.map(|(key, value)| (key.as_str().into(), template_value(value)));
            TemplateValue::mapping(pairs.collect())
        }
    }
}

/// The date that `datetime` holds, and the time if it has one.
fn moment(datetime: &Datetime) -> Option<Moment> {
    let date = datetime.date?;
    let offset = datetime.offset.map(|offset| match offset {
        Offset::Z => 0,
        Offset::Custom { minutes } => minutes.into(),
    });
    let time = datetime.time.map(|time| TimeOfDay {
        hour: time.hour.into(),
        minute: time.minute.into(),
        second: time.second.unwrap_or_default().into(),
        microsecond: time.nanosecond.unwrap_or_default() / 1000,
        offset,
    });
    Some(Moment {
        year: date.year.into(),
        month: date.month.into(),
        day: date.day.into(),
        time,
    })
}

impl<P> Setting<P> {
    pub(super) const fn flag(&self) -> Option<bool> {
        match self.value {
            SettingValue::Flag(flag) => Some(flag),
            _ => None,
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match &self.value {
            SettingValue::Text(text) => Some(text),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value `text` of a key in a TOML file.
    fn value(text: &str) -> SettingValue<()> {
        let table: toml::Table = format!("a = {text}").parse().expect("valid TOML");
        Setting::from(&table["a"]).value
    }

    #[test]
    fn test_a_value_of_toml_keeps_what_settings_take() {
        // Given
        let text = |text: &str| Setting {
            value: SettingValue::Text(text.to_string()),
            place: (),
        };

        // When / Then
        assert_eq!(value("true"), SettingValue::Flag(true));
        assert_eq!(value("-3"), SettingValue::Number("-3".to_string()));
        assert_eq!(
            value("['b', 'c']"),
            SettingValue::List(vec![text("b"), text("c")])
        );
        assert_eq!(
            value("{b = 1}"),
            SettingValue::Mapping(vec![(text("b"), Some(TemplateValue::integer("1")))])
        );
        for other in ["1.5", "2000-01-01"] {
            assert_eq!(value(other), SettingValue::Other, "{other}");
        }
    }

    #[test]
    fn test_a_value_of_toml_is_what_it_is_in_an_expression() {
        // Given
        let table = "a = [true, 1, 1.5, 'b', {c = 1979-05-27T07:32:00.5-08:00}, 07:32:00]";
        let table: toml::Table = table.parse().expect("valid TOML");
        let time = TimeOfDay {
            hour: 7,
            minute: 32,
            second: 0,
            microsecond: 500_000,
            offset: Some(-480),
        };
        let moment = Moment {
            year: 1979,
            month: 5,
            day: 27,
            time: Some(time),
        };

        // When
        let value = template_value(&table["a"]);

        // Then
        let expected = TemplateValue::list(vec![
            true.into(),
            TemplateValue::integer("1"),
            1.5.into(),
            "b".into(),
            TemplateValue::mapping(vec![("c".into(), moment.into())]),
            "07:32:00".into(),
        ]);
        assert_eq!(value, expected);
    }

    #[test]
    fn test_moment_has_a_time_only_if_one_is_written() {
        // Given
        let read = |text: &str| moment(&text.parse().expect("a date"));

        // When / Then
        assert_eq!(read("2000-01-02").map(|it| it.time), Some(None));
        let zoned = read("2000-01-02T03:04:05Z").and_then(|it| it.time);
        assert_eq!(zoned.and_then(|it| it.offset), Some(0));
        assert_eq!(read("03:04:05"), None);
    }

    #[test]
    fn test_flag_and_text_are_those_of_a_value_of_that_kind() {
        // Given
        let flag = Setting {
            value: SettingValue::Flag(true),
            place: 1,
        };
        let text = Setting {
            value: SettingValue::Text("a".to_string()),
            place: 2,
        };

        // When / Then
        assert_eq!((flag.flag(), flag.text()), (Some(true), None));
        assert_eq!((text.flag(), text.text()), (None, Some("a")));
    }
}
