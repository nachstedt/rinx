//! Where the results of two sources differ, in words for the author.

use serde_json::Value;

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
    let deeper = match (first, second) {
        (Value::Array(first), Value::Array(second)) => {
            let differing = first
                .iter()
                .zip(second)
                .find(|(first, second)| first != second);
            // One goes on where the other ends.
            let length = first.len().min(second.len());
            return Some(match differing {
                Some((first, second)) => difference_of(first, second),
                None => Difference {
                    first: described(first.get(length)),
                    second: described(second.get(length)),
                },
            });
        }
        (Value::Object(first), Value::Object(second)) if first.keys().eq(second.keys()) => first
            .iter()
            .zip(second.values())
            .find(|((_, first), second)| first != second)
            .map(|((name, first), second)| (name, first, second)),
        _ => None,
    };
    Some(match deeper {
        // Two plain values say little without the name of what they are of.
        Some((name, first, second)) if !first.is_object() && !first.is_array() => Difference {
            first: format!("`{name}` {}", described(Some(first))),
            second: format!("`{name}` {}", described(Some(second))),
        },
        Some((_, first, second)) => difference_of(first, second),
        None => Difference {
            first: described(Some(first)),
            second: described(Some(second)),
        },
    })
}

/// [`first_difference`] of two values known to differ.
fn difference_of(first: &Value, second: &Value) -> Difference {
    first_difference(first, second).unwrap_or_else(|| Difference {
        first: described(Some(first)),
        second: described(Some(second)),
    })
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
