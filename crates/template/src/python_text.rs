//! A value as Python's `str()` writes it, which is what Jinja2 puts on a page.
//! `MiniJinja` has spellings of its own, such as `true` for `True`.

use std::fmt::{self, Write};

use minijinja::Value;
use minijinja::value::{DynObject, ValueKind};

use crate::python_values::{PartialItem, PartialMapping, PartialSequence, SequenceKind, Set};

/// Why a value has no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoText {
    /// It would be longer than allowed.
    TooLong,
}

/// `str(value)`, unless that has more than `limit` bytes: a short expression
/// may stand for a list of any length.
pub(crate) fn python_text(value: &Value, limit: usize) -> Result<String, NoText> {
    let mut text = Limited {
        text: String::new(),
        limit,
    };
    let written = match value.as_str() {
        Some(plain) => text.write_str(plain),
        None => write_value(value, &mut text),
    };
    written.map(|()| text.text).map_err(|_| NoText::TooLong)
}

/// A text that takes no more than `limit` bytes.
struct Limited {
    text: String,
    limit: usize,
}

impl Write for Limited {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        if self.text.len() + piece.len() > self.limit {
            return Err(fmt::Error);
        }
        self.text.push_str(piece);
        Ok(())
    }
}

/// What stands for a part of a value that is not known.
const NOT_KNOWN: &str = "…";

/// Writes `value` as it stands in a list: `repr(value)`, which is `str(value)`
/// for all but a text or a date.
fn write_value(value: &Value, text: &mut Limited) -> fmt::Result {
    if let Some(plain) = value.as_str() {
        return write_quoted(plain, text);
    }
    if let Some(partial) = value.downcast_object_ref::<PartialSequence>() {
        return write_partial_sequence(partial, text);
    }
    match value.kind() {
        ValueKind::None | ValueKind::Undefined => text.write_str("None"),
        ValueKind::Bool => text.write_str(if value.is_true() { "True" } else { "False" }),
        ValueKind::Number => match f64::try_from(value.clone()) {
            Ok(number) if !value.is_integer() => text.write_str(&python_float(number)),
            _ => write!(text, "{value}"),
        },
        ValueKind::Map => {
            let partial = value.downcast_object_ref::<PartialMapping>();
            let pairs = value.as_object().and_then(DynObject::try_iter_pairs);
            text.write_char('{')?;
            for (index, (key, value)) in pairs.into_iter().flatten().enumerate() {
                if index > 0 {
                    text.write_str(", ")?;
                }
                write_value(&key, text)?;
                text.write_str(": ")?;
                if partial.is_some() && value.is_undefined() {
                    text.write_str(NOT_KNOWN)?;
                } else {
                    write_value(&value, text)?;
                }
            }
            if partial.is_some_and(PartialMapping::may_have_more) {
                let separator = if value.len() == Some(0) { "" } else { ", " };
                write!(text, "{separator}{NOT_KNOWN}")?;
            }
            text.write_char('}')
        }
        ValueKind::Seq | ValueKind::Iterable => {
            let is_tuple = value.is_tuple();
            let (open, close) = if is_tuple {
                ('(', ')')
            } else if value.downcast_object_ref::<Set>().is_none() {
                ('[', ']')
            } else if value.len() == Some(0) {
                // `{}` is a dict.
                return text.write_str("set()");
            } else {
                ('{', '}')
            };
            text.write_char(open)?;
            for (index, item) in value.try_iter().into_iter().flatten().enumerate() {
                if index > 0 {
                    text.write_str(", ")?;
                }
                write_value(&item, text)?;
            }
            if is_tuple && value.len() == Some(1) {
                text.write_char(',')?;
            }
            text.write_char(close)
        }
        _ => write!(text, "{value}"),
    }
}

/// Writes `sequence` as far as it is known.
fn write_partial_sequence(sequence: &PartialSequence, text: &mut Limited) -> fmt::Result {
    sequence.note_guess();
    let (open, close) = match sequence.kind() {
        SequenceKind::List => ('[', ']'),
        SequenceKind::Tuple => ('(', ')'),
        SequenceKind::Set => ('{', '}'),
    };
    text.write_char(open)?;
    for (index, item) in sequence.items().iter().enumerate() {
        if index > 0 {
            text.write_str(", ")?;
        }
        match item {
            PartialItem::Known(value) => write_value(value, text)?,
            PartialItem::Unknown | PartialItem::More => text.write_str(NOT_KNOWN)?,
        }
    }
    text.write_char(close)
}

/// Writes `plain` as `repr()` does, between single quotes unless it has some.
fn write_quoted(plain: &str, text: &mut Limited) -> fmt::Result {
    let quote = if plain.contains('\'') && !plain.contains('"') {
        '"'
    } else {
        '\''
    };
    text.write_char(quote)?;
    for character in plain.chars() {
        match character {
            '\n' => text.write_str("\\n"),
            '\r' => text.write_str("\\r"),
            '\t' => text.write_str("\\t"),
            '\\' => text.write_str("\\\\"),
            _ if character == quote => write!(text, "\\{quote}"),
            _ if character.is_control() => write!(text, "\\x{:02x}", u32::from(character)),
            _ => text.write_char(character),
        }?;
    }
    text.write_char(quote)
}

/// Python's `repr(number)`: the shortest digits that give the number, and an
/// exponent where that is shorter than many zeros.
#[must_use]
pub fn python_float(number: f64) -> String {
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use minijinja::value::Tuple;

    use super::*;

    fn text(value: impl Into<Value>) -> String {
        python_text(&value.into(), 100).expect("a short text")
    }

    #[test]
    fn test_python_text_writes_scalars_as_python_does() {
        assert_eq!(text(true), "True");
        assert_eq!(text(false), "False");
        assert_eq!(text(()), "None");
        assert_eq!(text(12), "12");
        assert_eq!(text(1e20), "1e+20");
        assert_eq!(text(2.0), "2.0");
        assert_eq!(text("a 'b'\n"), "a 'b'\n");
    }

    #[test]
    fn test_python_text_quotes_the_texts_in_a_list_or_mapping() {
        // Given
        let list = vec![Value::from("a"), Value::from(1), Value::from(())];
        let mapping = BTreeMap::from([("k", Value::from(list.clone())), ("l", Value::from(true))]);
        let quotes = ["it's", "\"it's\"", "\t\\\r\n\u{1}é"].map(Value::from);

        // When / Then
        assert_eq!(text(list), "['a', 1, None]");
        assert_eq!(
            text(Value::from_pairs(mapping)),
            "{'k': ['a', 1, None], 'l': True}"
        );
        assert_eq!(
            text(quotes.to_vec()),
            r#"["it's", '"it\'s"', '\t\\\r\n\x01é']"#
        );
    }

    #[test]
    fn test_python_text_gives_each_collection_its_brackets() {
        // Given
        let items = || vec![Value::from("a")];

        // When / Then
        assert_eq!(text(items()), "['a']");
        assert_eq!(text(Tuple::from(items())), "('a',)");
        assert_eq!(text(Value::from_object(Set(items()))), "{'a'}");
        assert_eq!(text(Value::from_object(Set(vec![]))), "set()");
    }

    #[test]
    fn test_python_text_gives_up_on_a_long_value() {
        // Given — a list that is never made as a whole
        let endless = Value::make_iterable(|| std::iter::repeat_n(1, usize::MAX));

        // When / Then
        assert_eq!(python_text(&endless, 1000), Err(NoText::TooLong));
        assert_eq!(python_text(&Value::from("abc"), 2), Err(NoText::TooLong));
        assert_eq!(python_text(&Value::from("abc"), 3), Ok("abc".to_string()));
    }

    #[test]
    fn test_python_float_is_pythons_repr() {
        // Given
        let cases = [
            (1.0, "1.0"),
            (0.1, "0.1"),
            (-1e15, "-1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e-7, "1.5e-07"),
            (0.0001, "0.0001"),
            (f64::NAN, "nan"),
            (f64::NEG_INFINITY, "-inf"),
        ];

        for (number, expected) in cases {
            // When / Then
            assert_eq!(python_float(number), expected);
        }
    }
}
