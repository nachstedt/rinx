//! Whole documents: how blocks nest, and what each of them becomes.

use rinx_ast::{Directive, Enumerator, EnumeratorFormat, InlineNode, ListItem, Node, SourceFormat};

use super::test_support::{markdown, reported, text};
use crate::{ParseCtx, SplicedText, parse, parse_document};

fn paragraph(content: &str) -> Node {
    Node::paragraph(vec![text(content)])
}

fn item(nodes: Vec<Node>) -> ListItem {
    ListItem {
        checkbox: None,
        nodes,
        block: None,
    }
}

fn quote(content: Vec<Node>) -> Node {
    Node::BlockQuote {
        content,
        attribution: None,
        block: None,
        classes: Vec::new(),
    }
}

#[test]
fn test_the_suffix_of_the_path_says_the_format() {
    // Given
    let source = "**a**\n===\n";

    // When
    let nodes = ["a.md", "a.rst"].map(|path| parse_document(path, source).nodes);

    // Then — a level-1 heading either way, but RST needs the longer line
    assert!(matches!(nodes[0][0], Node::Heading { level: 1, .. }));
    assert!(matches!(nodes[1][0], Node::Paragraph { .. }));
    assert_eq!(SourceFormat::of_path("a.md"), Some(SourceFormat::Markdown));
}

#[test]
fn test_blocks_nest_in_quotes_and_lists() {
    // Given
    let source = "> a\nlazy\n> - b\n>\n>   c\n>   1) d\n";

    // When
    let nodes = markdown(source);

    // Then
    let numbered = Node::EnumeratedList {
        start: Enumerator::arabic(EnumeratorFormat::RightParen, 1),
        items: vec![item(vec![paragraph("d")])],
        classes: Vec::new(),
    };
    let list = Node::BulletList {
        bullet: '-',
        items: vec![item(vec![paragraph("b"), paragraph("c"), numbered])],
        classes: Vec::new(),
    };
    assert_eq!(nodes, [quote(vec![paragraph("a\nlazy"), list])]);
}

#[test]
fn test_a_tight_list_is_like_a_loose_one() {
    // Given / When / Then
    assert_eq!(markdown("* a\n* b\n"), markdown("* a\n\n* b\n"));
    assert_ne!(markdown("* a\n+ b\n"), markdown("* a\n* b\n"));
}

#[test]
fn test_a_numbered_list_keeps_the_number_it_starts_with() {
    // Given
    let starts = ["0. a\n", "3. a\n7. b\n"].map(|source| match markdown(source).remove(0) {
        Node::EnumeratedList { start, items, .. } => (start, items.len()),
        node => panic!("a numbered list: {node:?}"),
    });

    // Then
    let from = |number| Enumerator::arabic(EnumeratorFormat::Period, number);
    assert_eq!(starts, [(from(0), 1), (from(3), 2)]);
    assert_eq!(reported("0. a\n"), []);
}

#[test]
fn test_raw_html_comments_and_breaks() {
    // Given
    let source = "a\n\n<div>\n  *b*\n</div>\n\n% c\n\n+++ d\n\n***\n\ne\n";

    // When
    let nodes = markdown(source);

    // Then
    assert_eq!(
        nodes,
        [
            paragraph("a"),
            Node::RawHtml {
                html: "<div>\n  *b*\n</div>".to_string(),
                block: None
            },
            Node::Comment,
            Node::Comment,
            Node::Transition { block: None },
            paragraph("e"),
        ]
    );
    assert_eq!(reported(source), []);
}

#[test]
fn test_a_transition_is_reported_where_docutils_allows_none() {
    // Given
    let source = "***\n\n# a\n\n---\n\n***\n\nb\n\n> ---\n\n- ***\n\n___\n";

    // When
    let found = reported(source);

    // Then
    assert_eq!(
        found,
        [
            ("transition.at-document-start", 1, 1),
            ("transition.at-document-start", 5, 1),
            ("transition.adjacent", 7, 1),
            ("transition.at-document-end", 15, 1),
        ]
    );
}

#[test]
fn test_blocks_nested_too_deeply_are_quoted() {
    // Given
    let depth = |levels: usize| {
        let source = format!("{}a\n", "> ".repeat(levels));
        let mut nodes = markdown(&source);
        let mut found = 0;
        while let Some(Node::BlockQuote { content, .. }) = nodes.first_mut() {
            nodes = std::mem::take(content);
            found += 1;
        }
        (found, nodes, reported(&source))
    };

    // When
    let (fits, inside, nothing) = depth(32);
    let (_, refused, too_deep) = depth(40);

    // Then
    assert_eq!((fits, inside, nothing), (32, vec![paragraph("a")], vec![]));
    let [
        Node::Directive {
            directive: Directive::RefusedSource { source, .. },
            ..
        },
    ] = refused.as_slice()
    else {
        panic!("an error block: {refused:?}");
    };
    assert_eq!(source, &format!("{}a", "> ".repeat(7)));
    assert_eq!(too_deep, [("block.depth-exceeded", 1, 67)]);
}

#[test]
fn test_neither_prolog_nor_epilog_is_added() {
    // Given
    let spliced = |text| SplicedText { name: "p", text };
    let ctx = ParseCtx::default()
        .with_prolog(spliced("prolog"))
        .with_epilog(spliced("epilog"));

    // When
    let document = parse("a.md", "a\n", &ctx).document;

    // Then
    assert_eq!(document.nodes.len(), 1);
    assert!(document.source_files.is_empty());
}

#[test]
fn test_a_jinja_template_is_rendered_before_it_is_read() {
    // Given
    let context = [("name".to_string(), "b".to_string())];
    let ctx = ParseCtx::default().with_jinja(&context);
    let source = "{% if true %}\n# {{ name }}\n{% endif %}\n[^x]\n";

    // When
    let document = parse("a.md", source, &ctx).document;

    // Then — the footnote is reported where it stands in the template
    assert!(
        matches!(&document.nodes[0], Node::Heading { text: title, .. } if *title == [text("b")])
    );
    let place = document.diagnostics[0].span.expect("positioned").start;
    assert_eq!((place.line, place.column), (4, 1));
}

#[test]
fn test_line_endings_and_nul_characters() {
    // Given / When / Then
    assert_eq!(
        markdown("a\r\nb\r\rc\0\r\n"),
        [paragraph("a\nb"), paragraph("c\u{fffd}")]
    );
    assert_eq!(markdown(""), []);
}

#[test]
fn test_an_empty_quote_is_left_out_but_not_what_was_defined_in_it() {
    // Given
    let source = "[a]\n\n> [a]: https://1.org\n> [a]: https://2.org\n\n>\n\n> >\n";

    // When
    let nodes = markdown(source);

    // Then
    let [
        Node::Paragraph { content, .. },
        Node::BlockQuote {
            content: quoted, ..
        },
    ] = nodes.as_slice()
    else {
        panic!("a paragraph and the outer quote: {nodes:?}");
    };
    assert!(matches!(content[0], InlineNode::Hyperlink { .. }));
    assert_eq!(quoted, &[]);
    assert_eq!(reported(source), [("link.duplicate-definition", 4, 4)]);
    // Sphinx has left it out before it looks at the transitions.
    assert_eq!(
        reported(">\n\n***\n\na\n"),
        [("transition.at-document-start", 3, 1)]
    );
}

#[test]
fn test_a_definition_counts_wherever_it_stands() {
    // Given
    let source = "[a]\n\n> [A]: https://1.org\n\n[a]: https://2.org\n";

    // When
    let nodes = markdown(source);

    // Then
    let Node::Paragraph { content, .. } = &nodes[0] else {
        panic!("a paragraph: {nodes:?}");
    };
    let InlineNode::Hyperlink { target, .. } = &content[0] else {
        panic!("a link: {content:?}");
    };
    assert!(format!("{target:?}").contains("https://1.org"));
    assert_eq!(reported(source), [("link.duplicate-definition", 5, 2)]);
}
