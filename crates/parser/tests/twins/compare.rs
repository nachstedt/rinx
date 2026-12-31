//! Comparing the documents of two texts.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use rinx_ast::{Domain, SourceFormat, comparable_nodes, is_suppressed, with_roles_as_in_markdown};
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, ParserConfig, load_parser_config, parse, role_specs};
use serde_json::Value;

use crate::bare::with_bare_names;
use crate::colons::with_colons;
use crate::support::{Files, for_each_directive, schema};

/// What a text becomes.
struct Outcome {
    /// Its metadata and nodes, without what differs between twins.
    nodes: String,
    /// The codes of its diagnostics, and whether a comment silences each.
    codes: Vec<(&'static str, bool)>,
    /// What the diagnostics say.
    messages: Vec<String>,
}

/// A configuration with the extensions that write what reStructuredText can say.
static EXTENDED: LazyLock<ParserConfig> = LazyLock::new(|| extended_with(&BTreeSet::new()));

/// The same with `names`, those of directives that need no braces.
fn extended_with(names: &BTreeSet<String>) -> ParserConfig {
    let extensions = "[\"attrs_block\", \"colon_fence\", \"dollarmath\"]";
    let names: Vec<_> = names.iter().collect();
    load_parser_config(&format!(
        "[myst]\nenable_extensions = {extensions}\nfence_as_directive = {names:?}\n"
    ))
    .expect("a configuration")
}

/// The outcome of `text`, in the format of the suffix of `path`.
fn outcome(path: &str, text: &str, schema: &EntitySchema, config: &ParserConfig) -> Outcome {
    let ctx = ParseCtx::new(Domain::Py, &Files).with_schema(schema);
    let ctx = ctx.with_parser_config(config);
    let document = parse(path, text, &ctx).document;
    let format = SourceFormat::of_path(path).expect("a document's suffix");
    let mut nodes = comparable_nodes(&(&document.metadata, &document.nodes), format);
    // Only what is quoted from RST: a page quotes in its own format.
    if format == SourceFormat::Rst {
        respell_roles(&mut nodes);
    }
    Outcome {
        nodes: serde_json::to_string_pretty(&nodes).expect("a JSON value"),
        codes: document
            .diagnostics
            .iter()
            .map(|found| {
                let silenced = is_suppressed(&document.suppressions, found.code, found.span);
                (found.code.as_str(), silenced)
            })
            .collect(),
        messages: document
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect(),
    }
}

/// Writes each role in the texts of `value` as Markdown does. A document shows a
/// refused role as a text like any other.
fn respell_roles(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(respell_roles),
        Value::Object(fields) => fields.values_mut().for_each(respell_roles),
        Value::String(text) if text.contains(":`") => *text = with_roles_as_in_markdown(text),
        _ => {}
    }
}

/// Whether `message` names a directive, a role or a comment as
/// reStructuredText writes it.
fn is_spelled_in_rst(message: &str) -> bool {
    message.contains("'::'")
        || message.contains(".. noqa")
        || with_roles_as_in_markdown(message) != message
        || names_role(message)
        || message.split(".. ").skip(1).any(|after| {
            let name = after.split(char::is_whitespace).next().unwrap_or("");
            name.trim_end_matches(['`', ',', ';']).ends_with("::")
        })
}

/// The name of every option of every directive.
static OPTIONS: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let mut names = BTreeSet::new();
    for_each_directive(&schema(), |_, spec| {
        for option in spec.option_specs() {
            names.extend(option.names().map(ToString::to_string));
        }
    });
    names
});

/// Whether `message` holds the `:name:` of a role that is no option's too,
/// which both formats write so.
fn names_role(message: &str) -> bool {
    role_specs().flat_map(|spec| spec.names).any(|name| {
        let before = message.split(&format!(":{name}:")).next().unwrap_or("");
        // Not the end of a name with a domain, `std:option:`.
        let is_named = before.len() < message.len() && !before.ends_with(char::is_alphanumeric);
        is_named && !OPTIONS.contains(*name)
    })
}

/// Whether `text`, reStructuredText, holds a directive nothing knows, whose
/// twins agree whatever they say.
pub(crate) fn holds_unknown_directive(text: &str, schema: &EntitySchema) -> bool {
    let codes = outcome("a.rst", text, schema, &EXTENDED).codes;
    codes.iter().any(|(code, _)| *code == "directive.unknown")
}

/// How the twins `rst` and `myst` differ, the latter with its fences as they are
/// or written with colons or without braces, or `None` when they do not.
pub(crate) fn difference(rst: &str, myst: &str, schema: &EntitySchema) -> Option<String> {
    let expected = outcome("a.rst", rst, schema, &EXTENDED);
    let differs =
        |myst: &str, config: &ParserConfig| difference_from(&expected, rst, myst, schema, config);
    let (bare, names) = with_bare_names(myst);
    differs(myst, &EXTENDED)
        .or_else(|| differs(&with_colons(myst), &EXTENDED))
        .or_else(|| differs(&bare, &extended_with(&names)))
}

/// How `myst` differs from `expected`, the outcome of its twin `rst`.
fn difference_from(
    expected: &Outcome,
    rst: &str,
    myst: &str,
    schema: &EntitySchema,
    config: &ParserConfig,
) -> Option<String> {
    let found = outcome("a.md", myst, schema, config);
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
        ".. note::\n\n   .. no-such-directive:: c\n",
        &schema
    ));
    assert!(!holds_unknown_directive(".. note:: a\n", &schema));
}

#[test]
fn test_is_spelled_in_rst_finds_a_directives_marker() {
    // Given / When / Then
    assert!(is_spelled_in_rst("`.. req::` requires `:title:`"));
    assert!(is_spelled_in_rst("'x' follows the '::'"));
    assert!(is_spelled_in_rst(":numref: title 'x' is wrong"));
    assert!(is_spelled_in_rst("use :nope:`x`"));
    assert!(is_spelled_in_rst("this `.. noqa:` suppresses nothing"));
    assert!(!is_spelled_in_rst("this `% noqa:` suppresses nothing"));
    assert!(!is_spelled_in_rst("{pep} is wrong, unlike `:class:`"));
    assert!(!is_spelled_in_rst("`{req}` requires `:title:`"));
    assert!(!is_spelled_in_rst("and so on .. std::vector is a name"));
}
