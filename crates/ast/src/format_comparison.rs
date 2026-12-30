//! Comparing what is written in reStructuredText with what is written in
//! Markdown.
//!
//! The same content gives the same nodes in either format, but for where it is
//! written, for how an error block quotes it and for the format a node names.
//! [`comparable_nodes`] takes those out, so that two texts with the same mistake are equal too.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::Value;

use crate::entity::EntityId;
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
    strip(&mut value, None);
    if format == SourceFormat::Rst {
        respell_refused_roles(&mut value);
    }
    value
}

/// Takes out of `value` what differs between the formats: where something is
/// written and in which format, how an error block quotes it, options included,
/// and what the block says about it, and the ids of entities that have none in the source, which are
/// made from the place in the document.
///
/// `generated_id` is such an id of the entity that `value` stands in.
fn strip(value: &mut Value, generated_id: Option<&str>) {
    match value {
        Value::Array(items) => {
            items.retain(|item| !is_position(item));
            for item in items {
                strip(item, generated_id);
            }
        }
        Value::Object(fields) => {
            if let Some(entity) = fields.get_mut("Entity") {
                let id = generated_id_of(entity);
                if let (Some(_), Value::Object(entity)) = (&id, &mut *entity) {
                    entity.remove("id");
                }
                strip(entity, id.as_deref());
                return;
            }
            // A diagram keeps the id of the entity it stands in.
            if let (Some(_), Some(Value::Object(diagram))) = (generated_id, fields.get_mut("Uml")) {
                diagram.retain(|name, id| name != "entity" || id.as_str() != generated_id);
            }
            // The numbers `SourceMap` keeps places under. What is folded over
            // several lines has none.
            let is_number = |name: &str, field: &Value| {
                matches!(name, "block" | "id") && (field.is_number() || field.is_null())
            };
            fields.retain(|name, field| !is_position(field) && !is_number(name, field));
            for (node, different) in [
                ("Unknown", &["source"][..]),
                ("Malformed", &["source", "message", "body"]),
                ("RefusedSource", &["source", "message"]),
                ("AnyReference", &["format"]),
            ] {
                if let Some(Value::Object(node)) = fields.get_mut(node) {
                    node.retain(|name, _| !different.contains(&name.as_str()));
                }
            }
            if let Some(Value::String(body)) = fields.get_mut("body") {
                // A blank line there tells content from options in RST alone.
                *body = body.trim_start_matches('\n').to_string();
            }
            for field in fields.values_mut() {
                strip(field, generated_id);
            }
        }
        _ => {}
    }
}

/// Whether `value` is a span.
fn is_position(value: &Value) -> bool {
    value
        .get("start")
        .is_some_and(|start| start.get("line").is_some())
}

/// The id of `entity` if rinx made it, because none is written.
fn generated_id_of(entity: &Value) -> Option<String> {
    let id = entity.get("id")?;
    // What is written in the source has a number.
    let is_written = id.get("id").is_some_and(Value::is_number);
    let id = EntityId::new(id.get("value")?.as_str()?).ok()?;
    let is_generated = id.is_generated(entity.get("type_name")?.as_str()?);
    (!is_written && is_generated).then(|| id.as_str().to_string())
}

/// Writes each role that a refused one in `value` quotes as Markdown does, also
/// in the name a glossary's term has from its text. Any other text is the
/// author's, who may write about roles.
fn respell_refused_roles(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(respell_refused_roles),
        Value::Object(fields) => {
            if fields.get("text").is_some_and(holds_refused_role)
                && let Some(name) = fields.get_mut("name")
            {
                respell_roles(name);
            }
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

/// Whether a refused role stands in `value`, at any depth.
fn holds_refused_role(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(holds_refused_role),
        Value::Object(fields) => fields
            .iter()
            .any(|(name, field)| name == "RefusedRole" || holds_refused_role(field)),
        _ => false,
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
    fn test_the_format_an_any_reference_names_does_not_count() {
        // Given
        let nodes = json!([
            {"AnyReference": {"target": "a", "format": "markdown"}},
            {"NumberReference": {"format": "x"}},
        ]);

        // When / Then
        let expected = json!([
            {"AnyReference": {"target": "a"}},
            {"NumberReference": {"format": "x"}},
        ]);
        assert_eq!(rst(&nodes), expected);
    }

    #[test]
    fn test_the_generated_id_of_an_entity_does_not_count() {
        // Given
        let entity = |id: &str, number: Value| {
            let id = json!({"value": id, "id": number});
            let diagram = json!({"Uml": {"entity": id["value"], "source": "a"}});
            let place = json!({"start": {"line": id["id"]}});
            json!({"Entity": {"type_name": "spec", "id": id, "sections": [diagram], "span": place}})
        };
        let equal = |first: &Value, second: &Value| rst(first) == rst(second);
        let first = entity("S_spec-0a1b2c3d", Value::Null);

        // When / Then
        assert!(equal(&first, &entity("S_spec-00000000", Value::Null)));
        for other in [
            entity("S_spec-00000000", json!(1)),
            entity("S_spec-1", Value::Null),
            entity("S_req-00000000", Value::Null),
        ] {
            assert!(!equal(&first, &other), "{other}");
        }
    }

    #[test]
    fn test_a_text_like_a_generated_id_counts() {
        // Given
        let nodes = json!([
            {"Literal": "req-0a1b2c3d"},
            {"Uml": {"entity": "req-0a1b2c3d"}},
            {"Entity": {"type_name": "req", "id": {"value": "a"}, "sections": ["req-0a1b2c3d"]}},
        ]);

        // When / Then
        assert_eq!(rst(&nodes), nodes);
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
    fn test_a_term_is_named_by_the_refused_role_in_its_text() {
        // Given
        let term = |name: &str, text: Value| json!({"name": name, "text": [{"Strong": [text]}]});
        let refused = |text: &str| json!({"RefusedRole": {"text": text}});

        // When / Then
        assert_eq!(
            rst(&term(":nope:`x`", refused(":nope:`x`"))),
            term("{nope}`x`", refused("{nope}`x`"))
        );
        let written = term(":nope:`x`", json!({"Literal": ":nope:`x`"}));
        assert_eq!(rst(&written), written);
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
