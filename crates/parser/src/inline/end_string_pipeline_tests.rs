//! End-to-end `parse()` pipeline tests for where a backquote ends the text of
//! a role or a phrase reference: docutils' end-string context, which every
//! other construct follows too.

use super::test_support::{paragraph, text, title};
use crate::parse_document;
use rinx_ast::{
    DiagnosticCode, HyperlinkTarget, InlineNode, LinkDestination, TargetName, inline_plain_text,
};

/// What each named hyperlink reference of the paragraph shows and leads to.
fn links(input: &str) -> Vec<(String, HyperlinkTarget)> {
    paragraph(input)
        .into_iter()
        .filter_map(|node| match node {
            InlineNode::Hyperlink { text, target, .. } => Some((inline_plain_text(&text), target)),
            _ => None,
        })
        .collect()
}

fn embedded_uri(uri: &str) -> HyperlinkTarget {
    HyperlinkTarget::embedded(LinkDestination::Uri(uri.to_string()))
}

#[test]
fn test_parse_reports_a_role_whose_backquote_a_letter_follows() {
    // Given
    let input = "See :title:`spam`s and *c*.";

    // When
    let inlines = paragraph(input);
    let codes: Vec<_> = parse_document("test.rst", input)
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect();

    // Then
    assert_eq!(
        inlines,
        vec![
            text("See :title:"),
            text("`"),
            text("spam`s and "),
            InlineNode::Emphasis(vec![InlineNode::Text("c".to_string())]),
            text("."),
        ]
    );
    assert_eq!(codes, vec![DiagnosticCode::InterpretedUnclosed]);
}

#[test]
fn test_parse_reports_a_phrase_reference_whose_suffix_a_letter_follows() {
    // Given — a named and an anonymous one, and one embedding a URI
    for (input, rest) in [
        ("See `spam`_s here.", "spam`_s here."),
        ("See `spam`__s here.", "spam`__s here."),
        ("See `spam`___ here.", "spam`___ here."),
        ("See `spam <u>`_s here.", "spam <u>`_s here."),
    ] {
        // When / Then
        assert_eq!(
            paragraph(input),
            vec![text("See "), text("`"), text(rest)],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_no_role_before_a_backquote_whitespace_or_a_backquote_follows() {
    // Given / When / Then
    assert_eq!(
        paragraph("See :title:` spam`."),
        vec![text("See :title:` spam`.")]
    );
    assert_eq!(
        paragraph("See :title:``spam``."),
        vec![
            text("See :title:"),
            InlineNode::Literal("spam".to_string()),
            text("."),
        ]
    );
}

#[test]
fn test_parse_keeps_a_backquote_that_closes_nothing_in_a_role() {
    // Given — after whitespace, before a letter, and an escaped one, for a
    // role of the table and one only the catch-all reads
    for (body, shown) in [("a ` b", "a ` b"), ("a`b", "a`b"), (r"a\` b", "a` b")] {
        // When / Then
        assert_eq!(
            paragraph(&format!("See :title:`{body}`.")),
            vec![text("See "), title(shown), text(".")],
            "{body}"
        );
        assert_eq!(
            paragraph(&format!("See :nope:`{body}`.")),
            vec![text("See "), text(&format!(":nope:`{body}`")), text("."),],
            "{body}"
        );
    }
}

#[test]
fn test_parse_keeps_a_backquote_that_closes_nothing_in_a_phrase_reference() {
    // Given / When / Then
    let named = HyperlinkTarget::Reference(TargetName::new("a ` b"));
    assert_eq!(links("`a ` b`_ c"), vec![("a ` b".to_string(), named)]);
    assert_eq!(
        links("`a`b <u>`_ c"),
        vec![("a`b".to_string(), embedded_uri("u"))]
    );
}

#[test]
fn test_parse_shows_refused_markup_with_its_backslashes() {
    // Given — a role and a reference, two roles, and an unknown role
    for input in [r":title:`\*a`_", r":sub:`\*a`:sup:", r"`\*a`:nope:"] {
        // When / Then
        assert_eq!(paragraph(input), vec![text(input)], "{input}");
    }
}

#[test]
fn test_parse_reads_an_escaped_backquote_in_a_suffix_roles_text() {
    // Given / When / Then
    assert_eq!(paragraph(r"`a\`b`:title:"), vec![title("a`b")]);
}

#[test]
fn test_parse_ends_a_role_after_an_escaped_space() {
    // Given — the space, escaped, is no whitespace before the end-string
    for input in [r":title:`a\ `", r"`a\ `", r"`a\ `:title:"] {
        // When / Then
        assert_eq!(paragraph(input), vec![title("a")], "{input}");
    }
}

#[test]
fn test_parse_leaves_a_quoted_backquote_before_a_reference_suffix_as_text() {
    // Given — rule 5: the first backquote is quoted, so opens no reference
    let input = "(`)a`_ b";

    // When / Then
    assert_eq!(paragraph(input), vec![text("(`)a`_ b")]);
}

#[test]
fn test_parse_reads_an_embedded_uri_ending_in_an_underscore_as_a_uri() {
    // Given — absolute URIs and an email address, which docutils' URI
    // pattern matches, and a relative one, which names a target
    let alias = HyperlinkTarget::embedded(LinkDestination::Name(TargetName::new("foo")));
    for (input, shown, target) in [
        (
            "`x <https://example.org/foo_>`_",
            "x",
            embedded_uri("https://example.org/foo_"),
        ),
        (
            "`<https://example.org/foo_>`_",
            "https://example.org/foo_",
            embedded_uri("https://example.org/foo_"),
        ),
        (
            "`x <me@example.org_>`_",
            "x",
            embedded_uri("mailto:me@example.org_"),
        ),
        ("`x <foo_>`_", "x", alias),
    ] {
        // When / Then
        assert_eq!(links(input), vec![(shown.to_string(), target)], "{input}");
    }
}

#[test]
fn test_parse_reads_an_anonymous_embedded_uri_ending_in_an_underscore_as_a_uri() {
    // Given / When / Then
    assert_eq!(
        paragraph("`x <https://example.org/foo_>`__"),
        vec![InlineNode::AnonymousHyperlink {
            text: "x".to_string(),
            target: LinkDestination::Uri("https://example.org/foo_".to_string()),
            span: Some(rinx_ast::Span::new(
                rinx_ast::Position::new(1, 1),
                rinx_ast::Position::new(1, 33)
            )),
        }]
    );
}
