//! A value as the text MyST-Parser makes a field of it (`dict_to_fm_field_list`):
//! `str()` of what a field may hold as it is, and `json.dumps()` of the rest.

use std::fmt::Write as _;

use super::value::{YamlMapping, YamlValue};
use crate::expansion_budget::ExpansionBudget;

/// The most values a field may hold (`_FM_FIELD_MAX_LENGTH`), each alias
/// counting as what it stands for.
const MAX_ITEMS: usize = 100_000;

/// The most bytes JSON puts around one value: two quotes and `, `.
const BYTES_AROUND_ITEM: usize = 4;

/// A value that is not too large with all of its aliases written out.
///
/// A few lines of YAML may stand for more than fits in memory, so a value has
/// no text but this one's.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Measured<'v>(&'v YamlValue);

impl<'v> Measured<'v> {
    /// `value`, unless it is more than a document may hold, `budget` being what
    /// its other values have left.
    pub(crate) fn new(value: &'v YamlValue, budget: &mut ExpansionBudget) -> Option<Self> {
        let extent = value.extent();
        let around = extent.items.saturating_mul(BYTES_AROUND_ITEM);
        let is_small = extent.items <= MAX_ITEMS;
        (is_small && budget.spend(extent.bytes.saturating_add(around))).then_some(Self(value))
    }

    /// The value itself.
    pub(crate) const fn value(self) -> &'v YamlValue {
        self.0
    }

    /// The text of a field with this value, or why it has none.
    pub(crate) fn text(self) -> Result<String, NoText> {
        if let Some(text) = scalar_text(self.0) {
            return Ok(text);
        }
        let mut json = String::new();
        write_json(self.0, &mut json)?;
        Ok(json)
    }
}

/// Why a value has no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoText {
    /// A list or mapping holds itself.
    HoldsItself,
    /// A mapping has a date for a key, which JSON cannot say.
    DateAsKey,
}

/// Python's `str(value)`, for one that holds no others and is not `None`.
pub(crate) fn scalar_text(value: &YamlValue) -> Option<String> {
    Some(match value {
        YamlValue::Text(text) => text.to_string(),
        YamlValue::Int(digits) => digits.clone(),
        YamlValue::Bool(true) => "True".to_string(),
        YamlValue::Bool(false) => "False".to_string(),
        YamlValue::Float(number) => float_text(*number),
        YamlValue::Date(date) => date.to_string(),
        YamlValue::DateTime(time) => time.iso_format(' '),
        YamlValue::Null
        | YamlValue::List(_)
        | YamlValue::Set(_)
        | YamlValue::Mapping(_)
        | YamlValue::Recursive => return None,
    })
}

/// Python's `repr(number)`: the shortest digits that give the number, and an
/// exponent where that is shorter than many zeros.
fn float_text(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let scientific = format!("{number:e}");
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if (-4..16).contains(&exponent) {
        // Always with a point.
        return format!("{number:?}");
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{digits}e{sign}{:02}", exponent.abs())
}

/// Adds `value` to `json` as `json.dumps` writes it.
///
/// It goes as deep as the value, which is bounded when it is read.
fn write_json(value: &YamlValue, json: &mut String) -> Result<(), NoText> {
    match value {
        YamlValue::Null => json.push_str("null"),
        YamlValue::Bool(true) => json.push_str("true"),
        YamlValue::Bool(false) => json.push_str("false"),
        YamlValue::Int(digits) => json.push_str(digits),
        YamlValue::Float(number) => json.push_str(&json_float(*number)),
        YamlValue::Text(text) => write_json_text(text, json),
        YamlValue::Date(date) => write_json_text(&date.to_string(), json),
        YamlValue::DateTime(time) => write_json_text(&time.iso_format('T'), json),
        YamlValue::List(list) => {
            json.push('[');
            for (index, item) in list.items().iter().enumerate() {
                if index > 0 {
                    json.push_str(", ");
                }
                write_json(&item.value, json)?;
            }
            json.push(']');
        }
        YamlValue::Set(set) => {
            // By its text, as MyST-Parser does, since Python's has no order.
            let mut items = Vec::with_capacity(set.items().len());
            for item in set.items() {
                let mut text = String::new();
                write_json(&item.value, &mut text)?;
                items.push(text);
            }
            items.sort_unstable();
            let _ = write!(json, "[{}]", items.join(", "));
        }
        YamlValue::Mapping(mapping) => write_json_mapping(mapping, json)?,
        YamlValue::Recursive => return Err(NoText::HoldsItself),
    }
    Ok(())
}

/// Adds `mapping`, whose keys JSON has as texts.
fn write_json_mapping(mapping: &YamlMapping, json: &mut String) -> Result<(), NoText> {
    json.push('{');
    for (index, (key, value)) in mapping.pairs().iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        let key = match &key.value {
            YamlValue::Text(text) => text.to_string(),
            YamlValue::Null => "null".to_string(),
            YamlValue::Bool(is_true) => is_true.to_string(),
            YamlValue::Int(digits) => digits.clone(),
            YamlValue::Float(number) => json_float(*number),
            _ => return Err(NoText::DateAsKey),
        };
        write_json_text(&key, json);
        json.push_str(": ");
        write_json(&value.value, json)?;
    }
    json.push('}');
    Ok(())
}

/// `number` as Python's JSON, which has words for what is none.
fn json_float(number: f64) -> String {
    match float_text(number).as_str() {
        "nan" => "NaN".to_string(),
        "inf" => "Infinity".to_string(),
        "-inf" => "-Infinity".to_string(),
        text => text.to_string(),
    }
}

/// Adds `text` in quotes, with an escape for all that is not printable ASCII.
fn write_json_text(text: &str, json: &mut String) {
    json.push('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            '\u{8}' => json.push_str("\\b"),
            '\u{c}' => json.push_str("\\f"),
            ' '..='~' => json.push(character),
            _ => {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    let _ = write!(json, "\\u{unit:04x}");
                }
            }
        }
    }
    json.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front_matter::read_yaml;

    /// The text of the field whose YAML is `yaml`.
    fn field(yaml: &str) -> Result<String, NoText> {
        let value = read_yaml(yaml).expect("YAML").value;
        let mut budget = ExpansionBudget::default();
        Measured::new(&value, &mut budget)
            .expect("a small value")
            .text()
    }

    #[test]
    fn test_only_a_value_that_is_small_with_its_aliases_is_measured() {
        // Given — a list, and one of a hundred times a thousand empty texts
        let small = read_yaml("[a, &a [b], *a]").expect("YAML").value;
        let bomb = format!("[&a [{}], {}]", "'', ".repeat(1000), "*a, ".repeat(99));
        let bomb = read_yaml(&bomb).expect("YAML").value;
        let mut budget = ExpansionBudget::default();

        // When / Then
        let measured = Measured::new(&small, &mut budget).expect("a small value");
        assert_eq!(measured.value(), &small);
        assert!(Measured::new(&bomb, &mut budget).is_none());
    }

    #[test]
    fn test_measuring_counts_what_is_written_around_empty_values() {
        // Given
        let empty = format!("[{}]", "'', ".repeat(90_000));
        let empty = read_yaml(&empty).expect("YAML").value;
        let mut budget = ExpansionBudget::default();

        // When
        let texts = (0..100).map_while(|_| Measured::new(&empty, &mut budget));
        let lengths: Vec<_> = texts.map(|it| it.text().expect("a text").len()).collect();

        // Then
        assert_eq!(lengths.len(), 46);
        assert!(lengths.iter().sum::<usize>() <= 16 * 1024 * 1024);
    }

    #[test]
    fn test_scalar_text_is_none_for_what_has_no_text_of_its_own() {
        for (yaml, expected) in [
            ("a", Some("a")),
            ("true", Some("True")),
            ("~", None),
            ("[a]", None),
        ] {
            // Given
            let value = read_yaml(yaml).expect("YAML").value;

            // When / Then
            assert_eq!(scalar_text(&value).as_deref(), expected);
        }
    }

    #[test]
    fn test_text_is_that_of_python() {
        // Given — what MyST-Parser 5.2.1 makes of each
        let cases = [
            ("a *b*", "a *b*"),
            ("true", "True"),
            ("off", "False"),
            ("1.50", "1.5"),
            ("0x10", "16"),
            ("2020-01-02 03:04:05Z", "2020-01-02 03:04:05+00:00"),
            ("~", "null"),
            (
                "[1, 2020-01-02, null, é, 2020-01-02 03:04:05]",
                "[1, \"2020-01-02\", null, \"\\u00e9\", \"2020-01-02T03:04:05\"]",
            ),
            (
                "{a: {1: yes}, 1.0: .inf, no: .nan, ~: -.INF}",
                "{\"a\": {\"1\": true}, \"1.0\": Infinity, \"false\": NaN, \"null\": -Infinity}",
            ),
            (
                "!!set {gamma, alpha, 1, 2020-01-02}",
                "[\"2020-01-02\", \"alpha\", \"gamma\", 1]",
            ),
            ("[]", "[]"),
            ("{}", "{}"),
        ];

        for (yaml, expected) in cases {
            // When / Then
            assert_eq!(field(yaml).as_deref(), Ok(expected), "{yaml}");
        }
    }

    #[test]
    fn test_text_says_why_json_cannot_say_a_value() {
        // Given
        let cases = [
            ("{2020-01-02: a}", NoText::DateAsKey),
            ("&a [*a]", NoText::HoldsItself),
            ("[{b: &a {c: *a}}]", NoText::HoldsItself),
        ];

        for (yaml, reason) in cases {
            // When / Then
            assert_eq!(field(yaml), Err(reason), "{yaml}");
        }
    }

    #[test]
    fn test_float_text_is_pythons_repr() {
        // Given
        let cases = [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (0.1, "0.1"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e300, "1.5e+300"),
            (0.0001, "0.0001"),
            (0.000_01, "1e-05"),
            (1.25e-7, "1.25e-07"),
            (f64::NEG_INFINITY, "-inf"),
        ];

        for (number, expected) in cases {
            // When / Then
            assert_eq!(float_text(number), expected);
        }
    }

    #[test]
    fn test_write_json_text_escapes_as_python_does() {
        // Given
        let mut json = String::new();

        // When
        write_json_text("a\"\\\n\r\t\u{8}\u{c}\u{7f}\u{1f600}/", &mut json);

        // Then
        assert_eq!(json, "\"a\\\"\\\\\\n\\r\\t\\b\\f\\u007f\\ud83d\\ude00/\"");
    }

    #[test]
    fn test_json_float_names_what_is_no_number() {
        // Given / When / Then
        assert_eq!(json_float(f64::NAN), "NaN");
        assert_eq!(json_float(2.0), "2.0");
    }
}
