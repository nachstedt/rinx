//! How the content of an inline container is written to an `.ast` and read
//! back: `#[serde(with = "container_content")]` on the field holding it.
//!
//! Content that is one text, which is all reStructuredText puts there, is
//! written as that string, and anything else as a list of nodes. Either is
//! read back, a list only as far as the parser nests markup itself.

use serde::de::value::SeqAccessDeserializer;
use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::inline_nesting::{MAX_INLINE_NESTING, nesting};
use crate::inline_node::InlineNode;

/// Writes `content`, a lone text as a string.
pub(crate) fn serialize<S: Serializer>(
    content: &[InlineNode],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match content {
        [InlineNode::Text(text)] => serializer.serialize_str(text),
        _ => content.serialize(serializer),
    }
}

/// Reads back what [`serialize`] writes, refusing content that nests deeper
/// than any the parser writes.
pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<InlineNode>, D::Error> {
    deserializer.deserialize_any(ContentVisitor)
}

/// Takes a string for a lone text, or a list of nodes.
struct ContentVisitor;

impl<'de> Visitor<'de> for ContentVisitor {
    type Value = Vec<InlineNode>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a text or a list of inline nodes")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
        self.visit_string(text.to_string())
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Self::Value, E> {
        Ok(vec![InlineNode::Text(text)])
    }

    fn visit_seq<A: SeqAccess<'de>>(self, nodes: A) -> Result<Self::Value, A::Error> {
        let content = Vec::<InlineNode>::deserialize(SeqAccessDeserializer::new(nodes))?;
        // The container itself is one level.
        if nesting(&content) < MAX_INLINE_NESTING {
            return Ok(content);
        }
        Err(de::Error::custom(format!(
            "inline markup nests more than {MAX_INLINE_NESTING} deep"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> InlineNode {
        InlineNode::Text(value.to_string())
    }

    fn read(json: &str) -> Result<InlineNode, String> {
        serde_json::from_str(json).map_err(|error| error.to_string())
    }

    #[test]
    fn test_a_lone_text_is_written_as_a_string_and_other_content_as_a_list() {
        // Given
        for (content, expected) in [
            (vec![text("a \"b\"")], r#"{"Strong":"a \"b\""}"#),
            (vec![text("")], r#"{"Strong":""}"#),
            (vec![], r#"{"Strong":[]}"#),
            (
                vec![text("a"), text("b")],
                r#"{"Strong":[{"Text":"a"},{"Text":"b"}]}"#,
            ),
            (
                vec![InlineNode::Emphasis(vec![text("a")])],
                r#"{"Strong":[{"Emphasis":"a"}]}"#,
            ),
        ] {
            let node = InlineNode::Strong(content);

            // When
            let json = serde_json::to_string(&node).expect("serializes");

            // Then
            assert_eq!(json, expected);
            assert_eq!(read(&json), Ok(node));
        }
    }

    #[test]
    fn test_a_lone_text_is_read_from_a_list_as_well() {
        // When
        let read = read(r#"{"Emphasis":[{"Text":"a"}]}"#);

        // Then
        assert_eq!(read, Ok(InlineNode::Emphasis(vec![text("a")])));
    }

    #[test]
    fn test_content_that_is_neither_is_refused() {
        // When
        let error = read(r#"{"Emphasis":3}"#).expect_err("a number is no content");

        // Then
        assert!(
            error.contains("expected a text or a list of inline nodes"),
            "{error}"
        );
    }
}
