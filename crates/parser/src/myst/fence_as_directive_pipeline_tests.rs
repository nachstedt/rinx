//! Fences whose name is a directive without braces.

use rinx_ast::{Directive, Node, TokenKind};
use serde_json::Value;

use super::test_support::{parse_with, places};
use crate::{Parsed, unplaced};

/// `text`, read with some names in `fence_as_directive`.
fn parsed(text: &str) -> Parsed {
    let settings = "fence_as_directive = [\"note\", \"figure\", \"math\", \"tip\", \"eval-rst\", \"zz\"]\n\
                    enable_extensions = [\"attrs_block\", \"colon_fence\"]\n";
    parse_with(settings, text)
}

/// The nodes of `text`, without their places, which braces move.
fn nodes(parsed: &Parsed) -> Value {
    /// Takes the places out of `value`.
    fn unplace(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                fields.remove("span");
                fields.values_mut().for_each(unplace);
            }
            Value::Array(items) => items.iter_mut().for_each(unplace),
            _ => {}
        }
    }
    let mut nodes = serde_json::to_value(unplaced(&parsed.document).nodes).expect("nodes");
    unplace(&mut nodes);
    nodes
}

/// What is reported for `text`.
fn reported(text: &str) -> Vec<(&'static str, u32, u32)> {
    places(&parsed(text).document.diagnostics)
}

#[test]
fn test_a_listed_name_is_a_directive_without_braces() {
    for (bare, braced) in [
        ("```note\n*a*\n```\n", "```{note}\n*a*\n```\n"),
        (
            "~~~  note a\n:class: b\n\nc\n~~~\n",
            "~~~  {note} a\n:class: b\n\nc\n~~~\n",
        ),
        (
            "> ```figure a.png\n> :alt: b\n>\n> c\n> ```\n",
            "> ```{figure} a.png\n> :alt: b\n>\n> c\n> ```\n",
        ),
        ("```python\na\n```\n", "```python\na\n```\n"),
    ] {
        // Given / When
        let read = parsed(bare);

        // Then
        assert_eq!(nodes(&read), nodes(&parsed(braced)), "{bare}");
        assert_eq!(places(&read.document.diagnostics), []);
    }
}

#[test]
fn test_attributes_above_are_options() {
    for (attributes, options) in [
        (
            "{#a .b}\n{.c}\n\n```figure x.png\n:width: 3em\n\nd\n```\n",
            "```{figure} x.png\n:name: a\n:class: b c\n:width: 3em\n\nd\n```\n",
        ),
        (
            "> {width=3em}\n> ```figure x.png\n> *d*\n>\n> e\n> ```\n",
            "> ```{figure} x.png\n> :width: 3em\n>\n> *d*\n>\n> e\n> ```\n",
        ),
        (
            "{.b}\n```note a\n:name: c\n\nd\n```\n",
            "```{note} a\n:name: c\n:class: b\n\nd\n```\n",
        ),
        ("{#c}\n```math\na\n```\n", "```{math}\n:name: c\na\n```\n"),
    ] {
        // Given / When
        let read = parsed(attributes);

        // Then
        assert_eq!(places(&read.document.diagnostics), [], "{attributes}");
        assert_eq!(nodes(&read), nodes(&parsed(options)), "{attributes}");
    }
}

#[test]
fn test_what_is_wrong_is_reported_where_it_stands() {
    // Given
    let cases = [
        (
            "a\n\n> {width=x}\n>\n> ```figure b.png\n> ```\n",
            ("image.invalid-length", 3, 4),
        ),
        ("{.a b=c}\n```note\nd\n```\n", ("attribute.unused", 1, 5)),
        (
            "{.a}\n```note\n:class: b\n\nd\n```\n",
            ("attribute.unused", 1, 2),
        ),
        (
            "{.a}\n```note {nope}`x`\n```\n",
            ("interpreted.unknown-role", 2, 9),
        ),
        (
            "{.a}\n```note\n:b: c\n\nd\n```\n",
            ("directive.unknown-option", 3, 1),
        ),
        (
            "{.a}\n```note\n:class: b\n\n{nope}`x`\n```\n",
            ("interpreted.unknown-role", 5, 1),
        ),
        (
            "{.a}\n```note\n:class: \"b\n```\n",
            ("directive.invalid-options", 3, 1),
        ),
        // What rinx does not have, by whatever name.
        ("```zz\n```\n", ("directive.unknown", 1, 1)),
        // Attributes are no options where braces show that a directive has its own.
        ("{.a}\n```{note}\nb\n```\n", ("attribute.unused", 1, 2)),
        // Only braces make it the fence of reStructuredText.
        ("```eval-rst\n*a*\n```\n", ("directive.unknown", 1, 1)),
    ];

    for (text, expected) in cases {
        // When / Then
        assert!(
            reported(text).contains(&expected),
            "{text}: {:?}",
            reported(text)
        );
    }
}

#[test]
fn test_a_fence_of_colons_needs_the_braces() {
    // Given / When
    let nodes = parsed(":::note\na\n:::\n").document.nodes;

    // Then
    let is_container = |node: &Node| matches!(node, Node::Directive { directive: Directive::Container { classes, .. }, .. } if classes == &["note"]);
    assert!(is_container(&nodes[0]), "{nodes:?}");
}

#[test]
fn test_the_name_is_coloured_as_that_of_a_directive() {
    // Given
    let parsed = parsed("{#a}\n```note\n:class: b\n```\n");

    // When
    let tokens = &parsed.source_map.syntax.tokens;

    // Then
    let names: Vec<_> = tokens
        .iter()
        .map(|token| {
            (
                token.kind,
                token.span.start.line,
                token.span.start.column,
                token.span.end.column,
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            (TokenKind::Directive, 2, 4, 8),
            (TokenKind::Option, 1, 2, 3),
            (TokenKind::Option, 3, 1, 8),
        ]
    );
}
