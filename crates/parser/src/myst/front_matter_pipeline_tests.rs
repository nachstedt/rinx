//! Front matter: a document's metadata, and what the page has of it.

use rinx_ast::{Directive, Document, Domain, Node};

use super::test_support::{markdown, reported};
use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};
use crate::{parse, parse_document};

/// The metadata of `source`, a Markdown document.
fn metadata(source: &str) -> Vec<(String, String)> {
    let Document { metadata, .. } = parse_document("a.md", source);
    metadata.into_iter().collect()
}

fn fields(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |&(name, text): &(&str, &str)| (name.to_string(), text.to_string());
    fields.iter().map(owned).collect()
}

/// What each error block at the top of `source` quotes.
fn quoted(source: &str) -> Vec<String> {
    markdown(source)
        .into_iter()
        .filter_map(|node| match node {
            Node::Directive {
                directive: Directive::RefusedSource { source, .. },
                ..
            } => Some(source),
            _ => None,
        })
        .collect()
}

#[test]
fn test_front_matter_is_the_metadata() {
    // Given — with the texts Sphinx' `env.metadata` has
    let source = "---\norphan: true\ntocdepth: 2\nnosearch:\ntitle: A *b*\n\
                  date: 2024-01-02\nversion: 1.50\nauthors: [é, b]\n'x y': |\n  a\n  b\n---\n\n# T\n";

    // When / Then
    assert_eq!(
        metadata(source),
        fields(&[
            ("authors", r#"["\u00e9", "b"]"#),
            ("date", "2024-01-02"),
            ("nosearch", "null"),
            ("orphan", "True"),
            ("title", "A *b*"),
            ("tocdepth", "2"),
            ("version", "1.5"),
            ("x y", "a\nb"),
        ])
    );
    assert_eq!(reported(source), []);
    assert!(matches!(markdown(source)[..], [Node::Heading { .. }]));
}

#[test]
fn test_malformed_front_matter_is_shown_and_the_rest_read() {
    // Given — the text above the page, and where it is reported
    let cases = [
        ("---\na: 1\nb: [c\n---", "front-matter.invalid-yaml", (3, 6)),
        (
            "---\na: 1\n\tb: c\n---",
            "front-matter.invalid-yaml",
            (2, 4),
        ),
        ("---\nx: é: b\n---", "front-matter.invalid-yaml", (2, 5)),
        ("---\n- a\n...", "front-matter.not-a-mapping", (2, 1)),
        ("---\n\n  a\n---", "front-matter.not-a-mapping", (3, 3)),
    ];

    for (front_matter, code, (line, column)) in cases {
        let source = format!("{front_matter}\n\n# T\n");

        // When / Then
        assert_eq!(reported(&source), [(code, line, column)], "{front_matter}");
        assert_eq!(quoted(&source), [front_matter]);
        assert_eq!(metadata(&source), []);
        assert_eq!(markdown(&source).len(), 2);
    }
}

#[test]
fn test_empty_front_matter_is_only_reported() {
    for source in ["---\n---\n\na\n", "---\n# a\n\n---\na\n"] {
        // Given / When / Then
        assert_eq!(reported(source), [("front-matter.not-a-mapping", 1, 1)]);
        assert_eq!(markdown(source).len(), 1, "{source}");
    }
}

#[test]
fn test_keys_that_set_up_the_parser_are_no_metadata() {
    // Given
    let source = "---\norphan: true\nmyst:\n  enable_extensions: [replacements]\n\
                  # more\nsubstitutions: {a: b}\nmystnb: {x: y}\n---\na\n";

    // When / Then
    assert_eq!(
        reported(source),
        [
            ("front-matter.invalid-setting", 4, 23),
            ("markdown.unsupported", 6, 1)
        ]
    );
    assert_eq!(quoted(source), ["substitutions: {a: b}"]);
    assert_eq!(metadata(source), fields(&[("orphan", "True")]));
}

#[test]
fn test_what_shares_a_line_is_quoted_once() {
    // Given
    let source = "---\n{myst: 1, html_meta: 2, a: &a [*a]}\n---\n";

    // When / Then
    assert_eq!(quoted(source), ["{myst: 1, html_meta: 2, a: &a [*a]}"]);
    assert_eq!(
        reported(source),
        [
            ("front-matter.invalid-setting", 2, 8),
            ("markdown.unsupported", 2, 11),
            ("front-matter.dropped", 2, 25)
        ]
    );
}

#[test]
fn test_what_makes_no_field_is_dropped() {
    // Given
    let source = "--- # a \na: &a [*a]\nb: {2024-01-01: c}\nd: e\n---\n";

    // When / Then
    assert_eq!(quoted(source), ["# a", "a: &a [*a]", "b: {2024-01-01: c}"]);
    assert_eq!(
        reported(source),
        [
            ("front-matter.dropped", 1, 5),
            ("front-matter.dropped", 2, 1),
            ("front-matter.dropped", 3, 1)
        ]
    );
    assert_eq!(metadata(source), fields(&[("d", "e")]));
}

#[test]
fn test_front_matter_of_a_list_item_is_no_metadata() {
    // Given
    let source = "- --- x\n  a: b\n  ---\n\n  c\n";

    // When / Then
    assert_eq!(metadata(source), []);
    assert_eq!(reported(source), [("front-matter.dropped", 1, 3)]);
}

#[test]
fn test_an_abstract_stays_on_the_page() {
    // Given
    let source = "---\nabstract: |\n  A *b* {nope}`c`\n\n  d\nDedication: ''\n---\n\nx\n";
    let field_list = ":abstract: A *b* c\n";

    // When
    let nodes = markdown(source);

    // Then
    assert_eq!(nodes.len(), 2);
    assert_eq!(reported(source), [("interpreted.unknown-role", 3, 9)]);
    let Node::Paragraph { content, .. } = &nodes[0] else {
        panic!("a paragraph: {nodes:?}");
    };
    let in_rst = parse_document("a.rst", field_list).nodes;
    let Node::Paragraph {
        content: in_rst, ..
    } = &in_rst[0]
    else {
        panic!("a paragraph: {in_rst:?}");
    };
    assert_eq!(content[..2], in_rst[..2]);
}

#[test]
fn test_embedded_rst_at_the_head_may_start_with_fields() {
    // Given — whether what stands above lets the field list be the metadata
    let cases = [
        ("", true),
        ("% x\n\n+++\n\n[a]: b\n\n", true),
        ("---\nmystnb: 1\n---\n", true),
        ("a\n\n", false),
        ("---\nx: 1\n---\n", false),
        ("# T\n\n", false),
    ];

    for (above, is_head) in cases {
        let source = format!("{above}```{{eval-rst}}\n:orphan:\n```\n");

        // When
        let is_orphan = metadata(&source).iter().any(|(name, _)| name == "orphan");

        // Then
        assert_eq!(is_orphan, is_head, "{source}");
    }
}

#[test]
fn test_a_line_below_the_fields_starts_no_document() {
    // Given / When / Then
    assert_eq!(reported("---\na: b\n---\n\n---\n\nc\n"), []);
    assert_eq!(
        reported("---\nmystnb: b\n---\n\n---\n\nc\n"),
        [("transition.at-document-start", 5, 1)]
    );
}

/// Holds one file, whatever it is asked for.
struct Included;

impl ParseFileLoader for Included {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let text = "---\norphan: true\nmyst: 1\n---\n\n```{eval-rst}\n:a: b\n```\n\nc\n";
        Ok(LoadedFile {
            id: path.to_string(),
            text: text.to_string(),
        })
    }
}

#[test]
fn test_front_matter_of_an_included_file_is_left_out() {
    // Given
    let ctx = ParseCtx::new(Domain::Py, &Included);

    // When
    let document = parse("a.md", "```{include} b.md\n```\n", &ctx).document;

    // Then
    assert!(document.metadata.is_empty());
    assert_eq!(document.nodes.len(), 2, "{:?}", document.nodes);
    assert_eq!(document.diagnostics, []);
}

#[test]
fn test_settings_apply_to_the_page_in_every_text_of_it() {
    // Given — a rule of the blocks, and one of the markup, in a directive's
    // argument and content as well
    let settings = "myst:\n  disable_syntax: [heading, emphasis]\n";
    let page = "# *a*\n\n```{note}\n# *b*\n```\n\n```{table} *c*\n| *d* |\n| - |\n```\n";

    // When
    let nodes = format!("{:?}", markdown(&format!("---\n{settings}---\n{page}")));

    // Then
    assert!(!nodes.contains("Heading") && !nodes.contains("Emphasis"));
    for text in ["# *a*", "# *b*", "*c*", "*d*"] {
        assert!(
            nodes.contains(&format!("Text({text:?})")),
            "{text}: {nodes}"
        );
    }
}

#[test]
fn test_a_page_that_reads_no_front_matter_shows_it() {
    // Given
    let source = "---\nmyst: {disable_syntax: [front_matter]}\ntitle: a\n---\n";

    // When / Then
    assert_eq!(metadata(source), []);
    assert_eq!(
        reported(source),
        [
            ("transition.at-document-start", 1, 1),
            ("heading.level-skipped", 2, 1)
        ]
    );
    assert!(matches!(
        &markdown(source)[..],
        [Node::Transition { .. }, Node::Heading { .. }]
    ));
}
