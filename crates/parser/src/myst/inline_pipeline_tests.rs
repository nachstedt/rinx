//! The markup within a paragraph.

use rinx_ast::{InlineNode, inline_plain_text};

use super::test_support::{inlines, markdown, reported, text};
use crate::{ParseCtx, ParserConfig, load_parser_config, parse};

#[test]
fn test_markup_nests() {
    // Given / When / Then
    assert_eq!(
        inlines("a **b *c* `d`** _e_"),
        [
            text("a "),
            InlineNode::Strong(vec![
                text("b "),
                InlineNode::Emphasis(vec![text("c")]),
                text(" "),
                InlineNode::Literal("d".to_string()),
            ]),
            text(" "),
            InlineNode::Emphasis(vec![text("e")]),
        ]
    );
}

#[test]
fn test_lines_escapes_and_entities_are_one_text() {
    // Given / When / Then
    assert_eq!(
        inlines("a  \\*b\nc &lt; d &amp;amp;\n"),
        [text("a  *b\nc < d &amp;")]
    );
}

#[test]
fn test_line_breaks_and_raw_html() {
    // Given / When / Then
    let html = |html: &str| InlineNode::RawHtml(html.to_string());
    assert_eq!(
        inlines("a  \nb\\\n<b class=\"x\">c</b> <!-- d -->"),
        [
            text("a"),
            InlineNode::LineBreak,
            text("b"),
            InlineNode::LineBreak,
            html("<b class=\"x\">"),
            text("c"),
            html("</b>"),
            text(" "),
            html("<!-- d -->"),
        ]
    );
}

#[test]
fn test_prose_is_set_in_smart_typography_unless_turned_off() {
    // Given
    let source = "\"a\" -- *'b'*... \\\"c\\\" &quot;d&quot; `\"e\" --` f\\\\-g";
    let config: ParserConfig =
        load_parser_config("smartquotes = false\n").expect("a valid configuration");

    // When
    let set = inline_plain_text(&inlines(source));
    let ctx = ParseCtx::default().with_parser_config(&config);
    let plain = parse("a.md", source, &ctx).document;

    // Then — a backslash the author wrote stays
    assert_eq!(set, "“a” – ‘b’… “c” “d” \"e\" -- f\\-g");
    let rinx_ast::Node::Paragraph { content, .. } = &plain.nodes[0] else {
        panic!("a paragraph");
    };
    assert_eq!(
        inline_plain_text(content),
        "\"a\" -- 'b'... \"c\" \"d\" \"e\" -- f\\-g"
    );
}

#[test]
fn test_roles_and_footnotes_are_shown_as_written_and_reported() {
    // Given
    let source = "a {ref}`b *c*` [^d] {e:f}``g ` h``";

    // When
    let nodes = inlines(source);

    // Then
    assert_eq!(inline_plain_text(&nodes), source);
    assert!(nodes.iter().all(|node| matches!(node, InlineNode::Text(_))));
    assert_eq!(
        reported(source),
        [
            ("markdown.unsupported", 1, 3),
            ("footnote.unsupported", 1, 16),
            ("markdown.unsupported", 1, 21),
        ]
    );
}

#[test]
fn test_markup_nested_too_deeply_loses_its_effect() {
    // Given
    let nested = |levels: usize| format!("{}a{}", "*b ".repeat(levels), " c*".repeat(levels));

    // When
    let fits = reported(&nested(20));
    let too_deep = reported(&nested(25));

    // Then
    assert_eq!(fits, []);
    assert_eq!(too_deep, [("inline.depth-exceeded", 1, 61)]);
    assert_eq!(markdown(&nested(25)).len(), 1);
}

#[test]
fn test_what_rst_marks_up_is_text() {
    // Given
    let source = "``a`` :ref:`b` |c| d_ `e <f>`_";

    // When
    let nodes = inlines(source);

    // Then
    let literal = |code: &str| InlineNode::Literal(code.to_string());
    assert_eq!(
        nodes,
        [
            literal("a"),
            text(" :ref:"),
            literal("b"),
            text(" |c| d_ "),
            literal("e <f>"),
            text("_"),
        ]
    );
}
