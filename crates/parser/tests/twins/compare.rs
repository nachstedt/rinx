//! Comparing the documents of two texts.

use rinx_ast::Domain;
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, parse};
use serde_json::Value;

use crate::support::Files;

/// What a text becomes.
struct Outcome {
    /// Its nodes, without what differs between twins.
    nodes: String,
    /// The codes of its diagnostics.
    codes: Vec<&'static str>,
    /// What the diagnostics say.
    messages: Vec<String>,
}

/// The outcome of `text`, in the format of the suffix of `path`.
fn outcome(path: &str, text: &str, schema: &EntitySchema) -> Outcome {
    let ctx = ParseCtx::new(Domain::Py, &Files).with_schema(schema);
    let document = parse(path, text, &ctx).document;
    let mut nodes = serde_json::to_value(&document.nodes).expect("the nodes serialize");
    strip(&mut nodes);
    Outcome {
        nodes: serde_json::to_string_pretty(&nodes).expect("a JSON value"),
        codes: document
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect(),
        messages: document
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect(),
    }
}

/// Takes out of `value` what differs between twins: where something is
/// written, how an error block quotes it, options included, and what the block
/// says about it, and an id made from the path of the document.
fn strip(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.retain(|item| !is_position(item));
            items.iter_mut().for_each(strip);
        }
        Value::Object(fields) => {
            // The numbers `rinx_ast::SourceMap` keeps places under.
            let is_number =
                |name: &str, field: &Value| matches!(name, "block" | "id") && field.is_number();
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

/// Whether `message` names a directive as reStructuredText writes it.
fn is_spelled_in_rst(message: &str) -> bool {
    message.contains("'::'")
        || message.split(".. ").skip(1).any(|after| {
            let name = after.split(char::is_whitespace).next().unwrap_or("");
            name.trim_end_matches(['`', ',', ';']).ends_with("::")
        })
}

/// Whether `text`, reStructuredText, holds a directive nothing knows, whose
/// twins agree whatever they say.
pub(crate) fn holds_unknown_directive(text: &str, schema: &EntitySchema) -> bool {
    let codes = outcome("a.rst", text, schema).codes;
    codes.contains(&"directive.unknown")
}

/// How the twins `rst` and `myst` differ, or `None` when they do not.
pub(crate) fn difference(rst: &str, myst: &str, schema: &EntitySchema) -> Option<String> {
    let expected = outcome("a.rst", rst, schema);
    let found = outcome("a.md", myst, schema);
    let foreign = found.messages.iter().find(|it| is_spelled_in_rst(it));
    if expected.nodes == found.nodes && expected.codes == found.codes && foreign.is_none() {
        return None;
    }
    let mut lines = vec![format!("--- RST\n{rst}\n--- MyST\n{myst}\n---")];
    if expected.codes != found.codes {
        lines.push(format!("codes: {:?} and {:?}", expected.codes, found.codes));
    }
    if let Some(message) = foreign {
        lines.push(format!("a message speaks RST: {message}"));
    }
    let differing = expected
        .nodes
        .lines()
        .zip(found.nodes.lines())
        .position(|(expected, found)| expected != found);
    if let Some(at) = differing {
        let from = at.saturating_sub(6);
        for (name, nodes) in [("RST", &expected.nodes), ("MyST", &found.nodes)] {
            let around: Vec<&str> = nodes.lines().skip(from).take(14).collect();
            lines.push(format!("{name}:\n{}", around.join("\n")));
        }
    }
    Some(lines.join("\n"))
}

#[test]
fn test_difference_shows_what_twins_do_not_share() {
    // Given
    let schema = EntitySchema::empty();

    // When / Then
    assert_eq!(difference("*a*", "*a*", &schema), None);
    let shown = difference("*a*", "**a**", &schema).expect("a difference");
    assert!(
        shown.contains("Emphasis") && shown.contains("Strong"),
        "{shown}"
    );
}

#[test]
fn test_holds_unknown_directive_looks_into_the_content() {
    // Given
    let schema = EntitySchema::empty();

    // When / Then
    assert!(holds_unknown_directive(
        ".. note::\n\n   .. sourcecode:: c\n",
        &schema
    ));
    assert!(!holds_unknown_directive(".. note:: a\n", &schema));
}

#[test]
fn test_is_spelled_in_rst_finds_a_directives_marker() {
    // Given / When / Then
    assert!(is_spelled_in_rst("`.. req::` requires `:title:`"));
    assert!(is_spelled_in_rst("'x' follows the '::'"));
    assert!(!is_spelled_in_rst("`{req}` requires `:title:`"));
    assert!(!is_spelled_in_rst("and so on .. std::vector is a name"));
}
