//! The value of a setting, whatever file it is written in.

use toml::Value;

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
    /// The names in a mapping or a set.
    Names(Vec<Setting<P>>),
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
            Value::Table(_) | Value::Float(_) | Value::Datetime(_) => SettingValue::Other,
        };
        Self { value, place: () }
    }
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
        for other in ["1.5", "2000-01-01", "{b = 1}"] {
            assert_eq!(value(other), SettingValue::Other, "{other}");
        }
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
