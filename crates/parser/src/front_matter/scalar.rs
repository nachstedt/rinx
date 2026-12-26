//! The type of a scalar, by the rules of YAML 1.1 as `PyYAML` 6 has them
//! (`resolver.py`, `constructor.py`): `yes` is a truth value, `012` is ten and
//! `1:30` is ninety.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use super::timestamp::{Timestamp, read_timestamp};
use super::value::YamlValue;

/// The patterns `Resolver.add_implicit_resolver` is given, by the tag each
/// stands for.
struct Patterns {
    float: Regex,
    int: Regex,
    timestamp: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let pattern = |pattern: &str| Regex::new(pattern).expect("a pattern of PyYAML is valid");
    Patterns {
        float: pattern(
            r"(?x)^(?:[-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+][0-9]+)?
            |\.[0-9][0-9_]*(?:[eE][-+][0-9]+)?
            |[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*
            |[-+]?\.(?:inf|Inf|INF)
            |\.(?:nan|NaN|NAN))$",
        ),
        int: pattern(
            r"(?x)^(?:[-+]?0b[0-1_]+
            |[-+]?0[0-7_]+
            |[-+]?(?:0|[1-9][0-9_]*)
            |[-+]?0x[0-9a-fA-F_]+
            |[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)$",
        ),
        timestamp: pattern(
            r"(?x)^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]
            |[0-9][0-9][0-9][0-9] -[0-9][0-9]? -[0-9][0-9]?
             (?:[Tt]|[\ \t]+)[0-9][0-9]?
             :[0-9][0-9] :[0-9][0-9] (?:\.[0-9]*)?
             (?:[\ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$",
        ),
    }
});

/// How many digits Python reads in a whole number.
const MAX_DIGITS: usize = 4300;

/// What a scalar without quotes or a tag is.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Plain {
    Value(YamlValue),
    /// `<<`, a key that takes in the pairs of another mapping.
    Merge,
    /// `=`, which means nothing but as a key.
    Equals,
}

/// The value of the scalar `text`, which has neither quotes nor a tag, or why
/// it has none.
pub(super) fn resolve_plain(text: &str) -> Result<Plain, String> {
    let tag = match text {
        "" | "~" | "null" | "Null" | "NULL" => return Ok(Plain::Value(YamlValue::Null)),
        "<<" => return Ok(Plain::Merge),
        "=" => return Ok(Plain::Equals),
        "yes" | "Yes" | "YES" | "no" | "No" | "NO" | "true" | "True" | "TRUE" | "false"
        | "False" | "FALSE" | "on" | "On" | "ON" | "off" | "Off" | "OFF" => "bool",
        // All that the patterns match starts so.
        _ if !text.starts_with(|first: char| first.is_ascii_digit() || "-+.".contains(first)) => {
            "str"
        }
        _ if PATTERNS.float.is_match(text) => "float",
        _ if PATTERNS.int.is_match(text) => "int",
        _ if PATTERNS.timestamp.is_match(text) => "timestamp",
        _ => "str",
    };
    construct(tag, text).map(Plain::Value)
}

/// The scalar `text` as the type `tag` names, as in `!!int`, or why it is none.
pub(super) fn construct(tag: &str, text: &str) -> Result<YamlValue, String> {
    let value = match tag {
        "str" => Some(YamlValue::Text(text.into())),
        "null" => Some(YamlValue::Null),
        "bool" => match text.to_lowercase().as_str() {
            "yes" | "true" | "on" => Some(YamlValue::Bool(true)),
            "no" | "false" | "off" => Some(YamlValue::Bool(false)),
            _ => None,
        },
        "int" => read_int(text).map(YamlValue::Int),
        "float" => read_float(text).map(YamlValue::Float),
        "timestamp" => read_timestamp(text).map(|timestamp| match timestamp {
            Timestamp::Date(date) => YamlValue::Date(date),
            Timestamp::DateTime(time) => YamlValue::DateTime(time),
        }),
        _ => return Err(unsupported_tag_message(tag)),
    };
    value.ok_or_else(|| {
        let kind = match tag {
            "bool" => "a truth value",
            "timestamp" => "a date there is",
            _ => "a number that can be read",
        };
        format!("'{}' is not {kind}", excerpt(text))
    })
}

/// What is said about the tag `name`, which is a project's own when it starts
/// with a `!` and one of YAML's otherwise.
pub(super) fn unsupported_tag_message(name: &str) -> String {
    let prefix = if name.starts_with('!') { "" } else { "!!" };
    format!("the tag '{prefix}{}' is not supported here", excerpt(name))
}

/// The most characters of a text a message quotes.
const MAX_QUOTED: usize = 60;

/// `text` as a message quotes it: cut short when it is long.
pub(crate) fn excerpt(text: &str) -> Cow<'_, str> {
    match text.char_indices().nth(MAX_QUOTED) {
        Some((end, _)) => Cow::Owned(format!("{}…", &text[..end])),
        None => Cow::Borrowed(text),
    }
}

/// `construct_yaml_int`: the digits Python writes for the number `text`.
fn read_int(text: &str) -> Option<String> {
    let text = text.replace('_', "");
    let (is_negative, digits) = split_sign(&text);
    let value = if let Some(binary) = digits.strip_prefix("0b") {
        read_digits(binary, 2)?.to_string()
    } else if let Some(hexadecimal) = digits.strip_prefix("0x") {
        read_digits(hexadecimal, 16)?.to_string()
    } else if digits.starts_with('0') {
        read_digits(digits, 8)?.to_string()
    } else if digits.contains(':') {
        let add =
            |sum: u128, place: &str| sum.checked_mul(60)?.checked_add(read_digits(place, 10)?);
        digits.split(':').try_fold(0, add)?.to_string()
    } else {
        let is_number = !digits.is_empty()
            && digits.len() <= MAX_DIGITS
            && digits.bytes().all(|byte| byte.is_ascii_digit());
        is_number.then(|| digits.to_string())?
    };
    let sign = if is_negative && value != "0" { "-" } else { "" };
    Some(format!("{sign}{value}"))
}

/// The number the `digits` stand for, unless there are too many or none.
fn read_digits(digits: &str, radix: u32) -> Option<u128> {
    // Rust reads a sign too.
    let is_number = digits.chars().all(|digit| digit.is_digit(radix));
    is_number
        .then(|| u128::from_str_radix(digits, radix).ok())
        .flatten()
}

/// `construct_yaml_float`.
fn read_float(text: &str) -> Option<f64> {
    let text = text.replace('_', "").to_lowercase();
    let (is_negative, digits) = split_sign(&text);
    let value = match digits {
        ".inf" => f64::INFINITY,
        ".nan" => f64::NAN,
        _ => {
            let add = |sum: f64, place: &str| Some(sum * 60.0 + place.parse::<f64>().ok()?);
            digits.split(':').try_fold(0.0, add)?
        }
    };
    Some(if is_negative { -value } else { value })
}

/// Whether `text` starts with a minus, and what follows its sign.
fn split_sign(text: &str) -> (bool, &str) {
    text.strip_prefix('-').map_or_else(
        || (false, text.strip_prefix('+').unwrap_or(text)),
        |digits| (true, digits),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(digits: &str) -> Plain {
        Plain::Value(YamlValue::Int(digits.to_string()))
    }

    #[test]
    fn test_resolve_plain_reads_whole_numbers() {
        // Given — what `yaml.safe_load` makes of each
        let cases = [
            ("0", "0"),
            ("-0", "0"),
            ("+12", "12"),
            ("-1_000", "-1000"),
            ("012", "10"),
            ("0b1_01", "5"),
            ("0xFf", "255"),
            ("1:30", "90"),
            ("-1:30:00", "-5400"),
            (
                "123456789012345678901234567890123456789012",
                "123456789012345678901234567890123456789012",
            ),
        ];

        for (text, digits) in cases {
            // When / Then
            assert_eq!(resolve_plain(text), Ok(int(digits)), "{text}");
        }
    }

    #[test]
    fn test_resolve_plain_reads_other_types() {
        // Given
        let value = |value| Ok(Plain::Value(value));
        let float = |number| value(YamlValue::Float(number));
        let text = |text: &str| value(YamlValue::Text(text.into()));

        // When / Then
        for (written, expected) in [
            ("", value(YamlValue::Null)),
            ("~", value(YamlValue::Null)),
            ("yes", value(YamlValue::Bool(true))),
            ("OFF", value(YamlValue::Bool(false))),
            ("1.50", float(1.5)),
            ("-1_0.e+2", float(-1000.0)),
            (".5", float(0.5)),
            ("1:30.5", float(90.5)),
            ("-.inf", float(f64::NEG_INFINITY)),
            // Not numbers in YAML 1.1.
            ("1e3", text("1e3")),
            ("1.0e3", text("1.0e3")),
            ("0o7", text("0o7")),
            ("08", text("08")),
            ("1.2.3", text("1.2.3")),
            ("yEs", text("yEs")),
            ("2020-1-2", text("2020-1-2")),
            ("-", text("-")),
            ("<<", Ok(Plain::Merge)),
            ("=", Ok(Plain::Equals)),
        ] {
            assert_eq!(resolve_plain(written), expected, "{written}");
        }
        assert!(matches!(
            resolve_plain(".NaN"),
            Ok(Plain::Value(YamlValue::Float(number))) if number.is_nan()
        ));
        assert!(matches!(
            resolve_plain("2020-01-02"),
            Ok(Plain::Value(YamlValue::Date(_)))
        ));
        assert!(matches!(
            resolve_plain("2020-1-2 03:04:05"),
            Ok(Plain::Value(YamlValue::DateTime(_)))
        ));
    }

    #[test]
    fn test_resolve_plain_refuses_what_python_does() {
        // Given
        let long = "1".repeat(MAX_DIGITS + 1);
        let texts = ["2021-99-99", "0b_", "0x_", long.as_str()];

        for text in texts {
            // When / Then
            assert!(resolve_plain(text).is_err(), "{text}");
        }
    }

    #[test]
    fn test_construct_reads_a_text_as_the_type_its_tag_names() {
        // Given / When / Then
        assert_eq!(construct("str", "1"), Ok(YamlValue::Text("1".into())));
        assert_eq!(construct("float", "1e3"), Ok(YamlValue::Float(1000.0)));
        assert_eq!(construct("null", "x"), Ok(YamlValue::Null));
        assert_eq!(construct("bool", "yEs"), Ok(YamlValue::Bool(true)));
        assert_eq!(
            construct("int", "a"),
            Err("'a' is not a number that can be read".to_string())
        );
        assert_eq!(
            construct("bool", "a"),
            Err("'a' is not a truth value".to_string())
        );
        assert_eq!(
            construct("binary", "a"),
            Err("the tag '!!binary' is not supported here".to_string())
        );
    }

    #[test]
    fn test_unsupported_tag_message_names_the_tag_as_written() {
        // Given / When / Then
        let message = "the tag '!a' is not supported here";
        assert_eq!(unsupported_tag_message("!a"), message);
        assert_eq!(construct("!a", "x"), Err(message.to_string()));
    }

    #[test]
    fn test_excerpt_cuts_a_long_text() {
        // Given / When / Then
        assert_eq!(excerpt(&"é".repeat(60)), "é".repeat(60));
        assert_eq!(excerpt(&"é".repeat(61)), format!("{}…", "é".repeat(60)));
        let refused = resolve_plain(&"9".repeat(5000)).expect_err("too many digits");
        assert!(refused.len() < 120, "{refused}");
    }

    #[test]
    fn test_read_digits_takes_digits_only() {
        // Given / When / Then
        assert_eq!(read_digits("ff", 16), Some(255));
        assert_eq!(read_digits("+1", 10), None);
        assert_eq!(read_digits("", 10), None);
        assert_eq!(read_digits(&"9".repeat(50), 10), None);
    }

    #[test]
    fn test_split_sign_takes_one_sign_off() {
        // Given / When / Then
        assert_eq!(split_sign("-1"), (true, "1"));
        assert_eq!(split_sign("+1"), (false, "1"));
        assert_eq!(split_sign("1"), (false, "1"));
    }

    #[test]
    fn test_read_float_refuses_what_is_no_number() {
        // Given / When / Then
        assert_eq!(read_float("a"), None);
        assert_eq!(read_float("+1_0.5"), Some(10.5));
    }
}
