//! Reading back the JSON artefacts an earlier phase wrote: a document's
//! `.ast` and the project's `.index`.
//!
//! `serde_json` refuses anything nested more than 128 deep, to protect the
//! stack. A document reaches that at about 20 nested lists, one level of which
//! is five of JSON, so it would parse and then fail the build. These artefacts
//! are read to the depth the parser may write instead, and no further.
//!
//! Every page's render reads the whole index, so an artefact pays for that
//! only when `serde_json` refused it: measuring how deep one nests goes
//! through all its bytes.

use anyhow::{Context, Result, ensure};
use serde::de::DeserializeOwned;

/// How deeply an artefact's objects and arrays may nest.
///
/// More than the deepest tree the parser builds: 33 levels of blocks, each
/// up to ten of JSON, around 20 of inline content, each up to three. The integration tests in `nesting_depth.rs` compare
/// the two.
const MAX_JSON_NESTING: usize = 512;

/// The value `json` holds, an artefact called `name` in the error.
///
/// Read with `serde_json`'s own limit first, which nearly every artefact
/// stays within. Whatever that fails on is read once more without it, so an
/// artefact that is broken rather than deep fails again for the same reason.
///
/// # Errors
///
/// Fails when `json` is no such value, or nests deeper than any the parser
/// writes: reading it could overflow the stack.
pub(super) fn read_artifact<T: DeserializeOwned>(json: &str, name: &str) -> Result<T> {
    if let Ok(value) = serde_json::from_str(json) {
        return Ok(value);
    }
    ensure!(
        json_nesting(json) <= MAX_JSON_NESTING,
        "Failed to deserialize {name}: nested more than {MAX_JSON_NESTING} deep"
    );
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    T::deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value))
        .with_context(|| format!("Failed to deserialize {name}"))
}

/// How deeply the objects and arrays of `json` nest, brackets inside its
/// strings not counted.
fn json_nesting(json: &str) -> usize {
    let mut depth = 0_usize;
    let mut deepest = 0;
    let mut in_string = false;
    let mut bytes = json.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' => in_string = !in_string,
            // The escaped character, which may be a quote, ends nothing.
            b'\\' if in_string => {
                bytes.next();
            }
            b'{' | b'[' if !in_string => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// `levels` arrays inside each other.
    fn nested_arrays(levels: usize) -> String {
        "[".repeat(levels) + &"]".repeat(levels)
    }

    #[test]
    fn test_json_nesting_counts_the_deepest_brackets_outside_strings() {
        // Given
        for (json, expected) in [
            ("1", 0),
            ("[]", 1),
            (r#"{"a": [1, {"b": 2}], "c": [[]]}"#, 3),
            (r#"["[[[", "\"[[", "\\", []]"#, 2),
        ] {
            // When / Then
            assert_eq!(json_nesting(json), expected, "{json}");
        }
    }

    #[test]
    fn test_read_artifact_reads_past_the_default_recursion_limit() {
        // Given
        let json = nested_arrays(MAX_JSON_NESTING);
        assert!(serde_json::from_str::<Value>(&json).is_err());

        // When
        let value = read_artifact::<Value>(&json, "AST");

        // Then
        assert!(value.is_ok_and(|value| value.is_array()));
    }

    #[test]
    fn test_read_artifact_reads_a_document_nested_as_deep_as_the_parser_follows() {
        // Given
        let text = "- ".repeat(1000) + "a";
        let ctx = rinx_parser::ParseCtx::default();
        let document = rinx_parser::parse("deep.rst", &text, &ctx).document;
        let json = serde_json::to_string(&document).unwrap();
        assert!(serde_json::from_str::<rinx_ast::Document>(&json).is_err());

        // When
        let read_back = read_artifact::<rinx_ast::Document>(&json, "AST");

        // Then
        assert_eq!(read_back.unwrap(), document);
    }

    #[test]
    fn test_read_artifact_refuses_nesting_no_parse_writes() {
        // Given — enough to overflow the stack, were it read
        let json = nested_arrays(1_000_000);

        // When
        let error = read_artifact::<Value>(&json, "AST").unwrap_err();

        // Then
        assert_eq!(
            error.to_string(),
            "Failed to deserialize AST: nested more than 512 deep"
        );
    }

    #[test]
    fn test_read_artifact_says_what_is_wrong_however_deep_the_artefact_nests() {
        // Given — a mistyped member behind nesting serde's own limit allows,
        // and behind nesting only the second reading gets past
        #[derive(Debug, serde::Deserialize)]
        struct Artifact {
            #[serde(rename = "body")]
            _body: Value,
            #[serde(rename = "count")]
            _count: usize,
        }
        for levels in [1, 200] {
            let json = format!(r#"{{"body": {}, "count": "x"}}"#, nested_arrays(levels));

            // When
            let error = read_artifact::<Artifact>(&json, "AST").unwrap_err();

            // Then
            assert_eq!(error.to_string(), "Failed to deserialize AST");
            let cause = error.root_cause().to_string();
            assert!(cause.contains("expected usize"), "{levels}: {cause}");
        }
    }

    #[test]
    fn test_read_artifact_names_what_could_not_be_read() {
        // Given
        for json in ["{", "[] x"] {
            // When
            let error = read_artifact::<Value>(json, "Project Index").unwrap_err();

            // Then
            assert_eq!(error.to_string(), "Failed to deserialize Project Index");
        }
    }
}
