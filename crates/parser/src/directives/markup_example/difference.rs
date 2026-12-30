//! Where the results of two sources differ, in words for the author.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// The most characters of a text that a message quotes.
const QUOTED: usize = 40;

/// What stands at the first place where two results differ.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Difference {
    /// What the first result has there.
    pub(super) first: String,
    /// What the second has.
    pub(super) second: String,
}

/// The first place where `first` and `second` differ, or `None` when they are
/// equal.
pub(super) fn first_difference(first: &Value, second: &Value) -> Option<Difference> {
    if first == second {
        return None;
    }
    Some(match (first, second) {
        (Value::Array(first), Value::Array(second)) => {
            let differing = first
                .iter()
                .zip(second)
                .find(|(first, second)| first != second);
            // One goes on where the other ends.
            let length = first.len().min(second.len());
            match differing {
                Some((first, second)) => difference_of(first, second),
                None => of_both(first.get(length), second.get(length)),
            }
        }
        (Value::Object(of_first), Value::Object(of_second))
            if of_first.keys().eq(of_second.keys())
                || (has_named_fields(of_first) && has_named_fields(of_second)) =>
        {
            let names: BTreeSet<_> = of_first.keys().chain(of_second.keys()).collect();
            let mut fields = names
                .into_iter()
                .map(|name| (name, of_first.get(name), of_second.get(name)));
            let differing = fields.find(|(_, first, second)| first != second);
            match differing {
                Some((name, first, second)) => difference_of_field(name, first, second),
                None => of_both(Some(first), Some(second)),
            }
        }
        _ => of_both(Some(first), Some(second)),
    })
}

/// Whether `fields` are those of a struct, not the name of an enum's variant
/// around its content.
fn has_named_fields(fields: &Map<String, Value>) -> bool {
    fields
        .keys()
        .all(|name| name.starts_with(|first: char| first.is_ascii_lowercase()))
}

/// The difference between two values of the field `name`, either of which may
/// be missing.
pub(super) fn difference_of_field(
    name: &str,
    first: Option<&Value>,
    second: Option<&Value>,
) -> Difference {
    match (first, second) {
        (Some(first), Some(second)) if first.is_object() || first.is_array() => {
            difference_of(first, second)
        }
        _ => {
            // A plain value says little without the name of what it is of.
            let named = |value: Option<&Value>| match value {
                Some(_) => format!("`{name}` {}", described(value)),
                None => described(None),
            };
            Difference {
                first: named(first),
                second: named(second),
            }
        }
    }
}

/// `first` and `second` themselves, in words.
fn of_both(first: Option<&Value>, second: Option<&Value>) -> Difference {
    Difference {
        first: described(first),
        second: described(second),
    }
}

/// [`first_difference`] of two values known to differ.
fn difference_of(first: &Value, second: &Value) -> Difference {
    first_difference(first, second).unwrap_or_else(|| of_both(Some(first), Some(second)))
}

/// `value` in a few words: a text in quotes, a node by its kind.
fn described(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "nothing".to_string(),
        Some(Value::String(text)) if text.chars().count() > QUOTED => {
            let start: String = text.chars().take(QUOTED).collect();
            format!("{start:?}…")
        }
        Some(Value::String(text)) => format!("{text:?}"),
        Some(Value::Array(items)) if items.is_empty() => "nothing".to_string(),
        Some(Value::Array(items)) => described(items.first()),
        Some(Value::Object(fields)) => match fields.iter().next() {
            // A directive is a node of that name around its own.
            Some((name, inner)) if name == "Directive" => {
                described(inner.get("directive").or(Some(inner)))
            }
            Some((name, Value::String(text))) if fields.len() == 1 => {
                format!("{name} {}", described(Some(&Value::String(text.clone()))))
            }
            Some((name, _)) => name.clone(),
            None => "nothing".to_string(),
        },
        Some(value) => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn words(first: &Value, second: &Value) -> Option<(String, String)> {
        first_difference(first, second).map(|found| (found.first, found.second))
    }

    fn pair(first: &str, second: &str) -> (String, String) {
        (first.to_string(), second.to_string())
    }

    #[test]
    fn test_equal_values_have_none() {
        // Given / When / Then
        assert_eq!(
            words(&json!([{"Text": "a"}]), &json!([{"Text": "a"}])),
            None
        );
    }

    #[test]
    fn test_the_innermost_place_is_described() {
        // Given
        let of = |inline| json!([{"Paragraph": {"content": [{"Text": "a "}, inline]}}]);

        // When / Then
        assert_eq!(
            words(&of(json!({"Text": "b"})), &of(json!({"Text": "c"}))),
            Some(pair("`Text` \"b\"", "`Text` \"c\""))
        );
        assert_eq!(
            words(&of(json!({"Literal": "b"})), &of(json!({"Emphasis": []}))),
            Some(pair("Literal \"b\"", "Emphasis"))
        );
    }

    #[test]
    fn test_what_one_result_lacks_is_nothing() {
        // Given
        let one = json!([{"Text": "a"}]);
        let two = json!([{"Text": "a"}, {"Directive": {"directive": {"Rubric": {}}}}]);

        // When / Then
        assert_eq!(words(&one, &two), Some(pair("nothing", "Rubric")));
        assert_eq!(
            words(&json!({"name": null}), &json!({"name": "a"})),
            Some(pair("`name` nothing", "`name` \"a\""))
        );
    }

    #[test]
    fn test_a_field_that_only_one_has_is_named() {
        // Given
        let cell = |more: Value| {
            let mut cell = json!({"content": [{"Text": "a"}], "width": 1});
            let fields = cell.as_object_mut().expect("fields");
            fields.extend(more.as_object().expect("fields").clone());
            json!([{"Cell": cell}])
        };
        let plain = cell(json!({}));

        // When / Then
        assert_eq!(
            words(&cell(json!({"align": "left"})), &plain),
            Some(pair("`align` \"left\"", "nothing"))
        );
        assert_eq!(
            words(&plain, &cell(json!({"classes": ["b"], "width": 2}))),
            Some(pair("nothing", "`classes` \"b\""))
        );
        assert_eq!(
            words(
                &cell(json!({"span": 1})),
                &cell(json!({"title": "b", "width": 2}))
            ),
            Some(pair("`span` 1", "nothing"))
        );
    }

    #[test]
    fn test_named_fields_are_told_from_a_variant() {
        // Given
        let is_struct = |value: Value| has_named_fields(value.as_object().expect("fields"));

        // When / Then
        assert!(is_struct(json!({"content": [], "align": null})));
        assert!(!is_struct(json!({"Paragraph": {}})));
    }

    #[test]
    fn test_a_long_text_is_cut() {
        // Given
        let long = json!("é".repeat(QUOTED + 1));

        // When / Then
        assert_eq!(
            described(Some(&long)),
            format!("\"{}\"…", "é".repeat(QUOTED))
        );
        assert_eq!(described(Some(&json!([]))), "nothing");
        assert_eq!(described(Some(&json!({}))), "nothing");
        assert_eq!(described(Some(&json!(true))), "true");
        assert_eq!(described(Some(&json!([1]))), "1");
    }
}
