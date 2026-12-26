//! Comparing what is written in reStructuredText with what is written in
//! Markdown.
//!
//! The same content gives the same nodes in either format, but for where it is
//! written and for how an error block quotes it. [`comparable_nodes`] takes
//! those out, so that two texts with the same mistake are equal too.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::Value;

use crate::source_format::SourceFormat;

/// `nodes`, which are written in `format`, as a value that equals that of the
/// same content in the other format.
///
/// # Panics
///
/// Never for anything of a document, all of which serializes: it is what a
/// `.ast` holds.
#[must_use]
pub fn comparable_nodes<T: Serialize + ?Sized>(nodes: &T, format: SourceFormat) -> Value {
    let mut value = serde_json::to_value(nodes).expect("a document serializes");
    strip(&mut value);
    if format == SourceFormat::Rst {
        respell_refused_roles(&mut value);
    }
    value
}

/// Takes out of `value` what differs between the formats: where something is
/// written, how an error block quotes it, options included, and what the block
/// says about it, and an id made from the path of the document.
fn strip(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.retain(|item| !is_position(item));
            items.iter_mut().for_each(strip);
        }
        Value::Object(fields) => {
            // The numbers `SourceMap` keeps places under. What is folded over
            // several lines has none.
            let is_number = |name: &str, field: &Value| {
                matches!(name, "block" | "id") && (field.is_number() || field.is_null())
            };
            fields.retain(|name, field| !is_position(field) && !is_number(name, field));
            for (node, texts) in [
                ("Unknown", &["source"][..]),
                ("Malformed", &["source", "message", "body"]),
                ("RefusedSource", &["source", "message"]),
            ] {
                if let Some(Value::Object(quoted)) = fields.get_mut(node) {
                    quoted.retain(|name, _| !texts.contains(&name.as_str()));
                }
            }
            if let Some(Value::String(body)) = fields.get_mut("body") {
                // A blank line there tells content from options in RST alone.
                *body = body.trim_start_matches('\n').to_string();
            }
            fields.values_mut().for_each(strip);
        }
        Value::String(text) if is_generated_id(text) => "generated".clone_into(text),
        _ => {}
    }
}

/// Whether `value` is a span.
fn is_position(value: &Value) -> bool {
    value
        .get("start")
        .is_some_and(|start| start.get("line").is_some())
}

/// Whether `text` is an entity's id made from a hash.
fn is_generated_id(text: &str) -> bool {
    let hash = text.trim_start_matches("REQ_").strip_prefix("req-");
    hash.is_some_and(|hash| hash.chars().all(|digit| digit.is_ascii_hexdigit()))
}

/// Writes each role that a refused one in `value` quotes as Markdown does. Any
/// other text is the author's, who may write about roles.
fn respell_refused_roles(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(respell_refused_roles),
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == "RefusedRole" {
                    respell_roles(field);
                } else {
                    respell_refused_roles(field);
                }
            }
        }
        _ => {}
    }
}

/// Writes each role in the texts of `value` as Markdown does.
fn respell_roles(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(respell_roles),
        Value::Object(fields) => fields.values_mut().for_each(respell_roles),
        Value::String(text) if text.contains(":`") => *text = with_roles_as_in_markdown(text),
        _ => {}
    }
}

/// `text` with `` {name}` `` for each `` :name:` ``.
#[must_use]
pub fn with_roles_as_in_markdown(text: &str) -> String {
    let is_in_name =
        |character: char| character.is_ascii_alphanumeric() || "_-+:".contains(character);
    let mut respelled = String::new();
    let mut rest = text;
    while let Some(end) = rest.find(":`") {
        let before = &rest[..end];
        let start = before.trim_end_matches(is_in_name).len();
        // Behind a backquote it is an option a message quotes.
        let role = before[start..]
            .strip_prefix(':')
            .filter(|name| !name.is_empty() && !before[..start].ends_with('`'));
        match role {
            Some(name) => {
                respelled.push_str(&before[..end - name.len() - ":".len()]);
                let _ = write!(respelled, "{{{name}}}`");
            }
            None => respelled.push_str(&rest[..end + ":`".len()]),
        }
        rest = &rest[end + ":`".len()..];
    }
    respelled + rest
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rst(value: &Value) -> Value {
        comparable_nodes(value, SourceFormat::Rst)
    }

    #[test]
    fn test_positions_and_their_numbers_do_not_count() {
        // Given
        let place = json!({"start": {"line": 1, "column": 1}, "end": {"line": 1, "column": 2}});
        let nodes = json!([{"Text": "a", "span": place, "block": 3, "id": null}, place]);

        // When / Then
        assert_eq!(rst(&nodes), json!([{"Text": "a"}]));
        assert_eq!(rst(&json!({"id": "REQ_1"})), json!({"id": "REQ_1"}));
    }

    #[test]
    fn test_an_error_block_counts_without_what_it_quotes() {
        // Given
        let nodes = json!([
            {"Unknown": {"name": "x", "source": ".. x::"}},
            {"Malformed": {"name": "y", "source": "", "message": "", "body": ""}},
            {"RefusedSource": {"name": "z", "source": "", "message": ""}},
        ]);

        // When / Then
        let expected = json!([
            {"Unknown": {"name": "x"}},
            {"Malformed": {"name": "y"}},
            {"RefusedSource": {"name": "z"}},
        ]);
        assert_eq!(rst(&nodes), expected);
    }

    #[test]
    fn test_a_generated_id_counts_as_any_other() {
        // Given / When / Then
        assert_eq!(rst(&json!("req-0a1b")), json!("generated"));
        assert_eq!(rst(&json!("REQ_req-0a1b")), json!("generated"));
        assert_eq!(rst(&json!("req-login")), json!("req-login"));
    }

    #[test]
    fn test_only_a_refused_role_is_spelled_as_in_markdown() {
        // Given
        let nodes = json!([
            {"RefusedRole": {"text": ":nope:`x`"}},
            {"Literal": ":ref:`x`"},
        ]);

        // When / Then
        let expected = json!([
            {"RefusedRole": {"text": "{nope}`x`"}},
            {"Literal": ":ref:`x`"},
        ]);
        assert_eq!(rst(&nodes), expected);
        assert_eq!(comparable_nodes(&nodes, SourceFormat::Markdown), nodes);
    }

    #[test]
    fn test_with_roles_as_in_markdown_changes_roles_alone() {
        // Given / When / Then
        assert_eq!(
            with_roles_as_in_markdown("é:c:func:`a` :b:`c` d:`e` ::`f` `:g:`"),
            "é{c:func}`a` {b}`c` d:`e` ::`f` `:g:`"
        );
    }
}
