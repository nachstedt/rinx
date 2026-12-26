//! The text of a result as a reader has it, without the places where a parser
//! split it.

use serde_json::Value;

/// Joins the texts that stand next to each other in a list in `value`, at any
/// depth.
///
/// The reStructuredText parser ends a text at an ignored role, which is a text
/// again, and Markdown's joins the two.
pub(super) fn join_neighbouring_texts(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.dedup_by(|item, before| match (text_of(before), text_of(item)) {
                (Some(before), Some(text)) => {
                    before.push_str(text);
                    true
                }
                _ => false,
            });
            items.iter_mut().for_each(join_neighbouring_texts);
        }
        Value::Object(fields) => fields.values_mut().for_each(join_neighbouring_texts),
        _ => {}
    }
}

/// The text that `node` consists of, if it is an `InlineNode::Text`.
fn text_of(node: &mut Value) -> Option<&mut String> {
    match node.as_object_mut()?.get_mut("Text")? {
        Value::String(text) => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use rinx_ast::InlineNode;
    use serde_json::json;

    use super::*;

    #[test]
    fn test_neighbouring_texts_are_joined_at_any_depth() {
        // Given
        let mut value = json!([{"Paragraph": {"content": [
            {"Text": "a"}, {"Text": "b"}, {"Text": "c"}, {"Strong": [{"Text": "d"}, {"Text": "e"}]},
            {"Text": "f"},
        ]}}]);

        // When
        join_neighbouring_texts(&mut value);

        // Then
        let joined = json!([{"Paragraph": {"content": [
            {"Text": "abc"}, {"Strong": [{"Text": "de"}]}, {"Text": "f"},
        ]}}]);
        assert_eq!(value, joined);
    }

    #[test]
    fn test_other_strings_stay_apart() {
        // Given
        let mut value = json!({"classes": ["a", "b"], "codes": [{"Code": "a"}, {"Code": "b"}]});
        let before = value.clone();

        // When
        join_neighbouring_texts(&mut value);

        // Then
        assert_eq!(value, before);
    }

    #[test]
    fn test_text_of_is_that_of_a_text_node() {
        // Given
        let text = InlineNode::Text("a".to_string());
        let mut node = serde_json::to_value(text).expect("a value");

        // When / Then
        assert_eq!(text_of(&mut node).map(|it| it.as_str()), Some("a"));
        assert_eq!(text_of(&mut json!({"Code": "a"})), None);
        assert_eq!(text_of(&mut json!("a")), None);
    }
}
