//! Images and admonitions written in HTML, from a page to its nodes.

use rinx_ast::{Directive, ImageOptions, InlineNode, Node, Position, retain_reportable};

use super::super::test_support::{
    extended, extended_inlines, extended_reported, inlines, markdown, places, text,
};
use crate::context::ParseCtx;
use crate::{load_parser_config, parse};

/// The one directive that `source` is, read with every extension.
fn directive(source: &str) -> Directive {
    match extended(source).as_slice() {
        [Node::Directive { directive, .. }] => directive.clone(),
        nodes => panic!("one directive: {nodes:?}"),
    }
}

/// The image that `source`, a block, is.
fn image(source: &str) -> ImageOptions {
    match directive(source) {
        Directive::Image(options) => *options,
        directive => panic!("an image: {directive:?}"),
    }
}

/// The title of the admonition `source`, its classes and its content.
fn admonition(source: &str) -> (Vec<InlineNode>, Vec<String>, Vec<Node>) {
    match directive(source) {
        Directive::Admonition {
            title: Some(title),
            classes,
            body,
            ..
        } => (title, classes, body),
        directive => panic!("an admonition: {directive:?}"),
    }
}

/// The HTML of the one block that `source` stays.
fn raw(source: &str) -> String {
    match extended(source).as_slice() {
        [Node::RawHtml { html, .. }] => html.clone(),
        nodes => panic!("raw HTML: {nodes:?}"),
    }
}

#[test]
fn test_an_image_within_text_is_that_of_markdown() {
    for (html, same) in [
        ("<img src=\"a.png\" alt=b>", "![b](a.png)"),
        (
            "<IMG width=30 class='x y' src=\"a.png\" alt=b title=\"&amp;\" />",
            "![b](a.png \"&\"){width=30 .x .y}",
        ),
        ("<img src=a.png alt=b name=c>", "![b](a.png){#c}"),
        ("<img src=a.png alt=b id=c>", "![b](a.png){#c}"),
    ] {
        // Given
        let markdown = format!("a {same} c");

        // When
        let found = extended_inlines(&format!("a {html} c"));

        // Then
        assert_eq!(found, extended_inlines(&markdown), "{html}");
    }
}

#[test]
fn test_an_image_of_its_own_is_the_directive() {
    // Given
    let html = "<img src=\"a.png\" alt=\"b *c*\" height=\" 2em\" class=\"d\" align=left name=e>";

    // When
    let found = image(html);

    // Then
    let same =
        "```{image} a.png\n:alt: b *c*\n:height: 2em\n:class: d\n:align: left\n:name: e\n```";
    let same = image(same);
    assert_eq!(
        (found.uri, found.alt, found.width, found.height),
        (same.uri, same.alt, same.width, same.height)
    );
    assert_eq!((found.align, found.classes), (same.align, same.classes));
    assert_eq!(
        found.name.map(|name| name.value().clone()),
        same.name.map(|name| name.value().clone())
    );
}

#[test]
fn test_images_in_a_row_are_one_each() {
    // Given
    let nodes = extended("<div class=admonition>a</div><img src=a.png>\n<img src=b.png>\n");

    // When / Then
    assert_eq!(nodes.len(), 3, "{nodes:?}");
}

#[test]
fn test_what_no_image_can_show_stays_html_and_is_reported() {
    for (html, places) in [
        ("<img alt=a>", vec![("image.no-destination", 1, 3)]),
        ("<img src>", vec![("image.no-destination", 1, 3)]),
        // As in `![a](javascript:b)`.
        ("<img src='javascript:a'>", vec![]),
        ("<img", vec![]),
        ("<b>", vec![]),
    ] {
        // Given
        let source = format!("a {html}");

        // When / Then
        assert_eq!(extended_inlines(&source), inlines(&source), "{html}");
        assert_eq!(extended_reported(&source), places, "{html}");
    }
    assert_eq!(
        raw("<img src='javascript:a'>\n"),
        "<img src='javascript:a'>"
    );
}

#[test]
fn test_an_admonition_holds_markdown() {
    // Given
    let source = "<div class=\"admonition tip\">\n<p class=title>A *b*</p>\n\
                  <p>c <b>d</b></p>\n- e\n</div>\n";

    // When
    let (title, classes, body) = admonition(source);

    // Then
    assert_eq!(title, extended_inlines("A *b*"));
    assert_eq!(classes, ["tip"]);
    assert_eq!(body, extended("c <b>d</b>\n\n- e\n"));
}

#[test]
fn test_an_admonition_without_a_title_is_a_note() {
    // Given / When
    let (title, classes, body) = admonition("<div class=admonition></div>");

    // Then
    assert_eq!(title, [text("Note")]);
    assert_eq!((classes, body), (Vec::new(), Vec::new()));
}

#[test]
fn test_admonitions_stand_in_one_another() {
    // Given
    let inner = "<div class=\"admonition dropdown\">\n<p>b</p>\n</div>";

    // When
    let (_, _, body) = admonition(&format!(
        "<div class=admonition>\n<p>a</p>\n{inner}\n</div>"
    ));

    // Then
    let [_, Node::Directive { directive, .. }] = body.as_slice() else {
        panic!("a paragraph and an admonition: {body:?}");
    };
    let Directive::Admonition { collapsible, .. } = directive else {
        panic!("an admonition: {directive:?}");
    };
    assert!(collapsible.is_some());
}

#[test]
fn test_html_that_goes_on_below_a_blank_line_stays_html() {
    // Given
    let source = "<div class=admonition>\n\n*a*\n\n</div>\n";

    // When / Then
    assert_eq!(extended(source), markdown(source));
    assert_eq!(extended_reported(source), []);
}

#[test]
fn test_html_is_left_alone_without_the_extensions() {
    // Given
    let source = "<img>\n\n<div class=admonition style=a></div>\n";

    // When
    let nodes = markdown(source);

    // Then
    let is_raw = |node: &Node| matches!(node, Node::RawHtml { .. });
    assert!(nodes.iter().all(is_raw), "{nodes:?}");
}

#[test]
fn test_reports_point_at_the_attribute_or_the_tag() {
    for (source, expected) in [
        ("a <img src=b.png onclick=c>", ("attribute.unused", 1, 18)),
        (
            "a\n<img src=b.png\nwidth=c>",
            ("attribute.invalid-value", 3, 1),
        ),
        ("> <img src=b.png\n>  style=c>", ("attribute.unused", 2, 4)),
        (
            "- <div class=admonition style=a>b</div>",
            ("attribute.unused", 1, 25),
        ),
        ("a\n\n<img alt=b>", ("image.no-destination", 3, 1)),
        // What an admonition holds is not where it was written.
        (
            "- <div class=admonition>\n  {a}`b`</div>",
            ("interpreted.unknown-role", 1, 3),
        ),
    ] {
        // Given / When
        let reports = extended_reported(source);

        // Then
        assert_eq!(reports, [expected], "{source}");
    }
}

#[test]
fn test_a_comment_suppresses_the_reports_of_html() {
    // Given
    let source = "% noqa: attribute.unused\n<img src=a.png b=c>\n";
    let config = "[myst]\nenable_extensions = [\"html_image\"]";
    let config = load_parser_config(config).expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);

    // When
    let document = parse("a.md", source, &ctx).document;

    // Then
    assert_eq!(places(&document.diagnostics), [("attribute.unused", 2, 16)]);
    let left = retain_reportable(&document.diagnostics, &document.suppressions);
    assert_eq!(left.count(), 0);
}

#[test]
fn test_an_image_is_placed_at_its_tag() {
    // Given
    let config = "[myst]\nenable_extensions = [\"html_image\"]";
    let config = load_parser_config(config).expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);

    // When
    let nodes = parse("a.md", "a\n\n  <img src=b.png>\n", &ctx)
        .document
        .nodes;

    // Then
    let Some(Node::Directive {
        directive: Directive::Image(options),
        ..
    }) = nodes.last()
    else {
        panic!("an image: {nodes:?}");
    };
    let start = options.span.map(|span| span.start);
    assert_eq!(start, Some(Position { line: 3, column: 3 }));
}

#[test]
fn test_classes_are_named_as_an_option_names_them() {
    // Given — MyST-Parser hands them to the directives `admonition` and `image`
    let page = "<div class=\"admonition Foo_Bar\">a</div>\n\n<img src=a.png class=\"Foo_Bar 12a\">\n\n\
                b <img src=a.png class=Foo_Bar>\n";

    // When
    let nodes = extended(page);

    // Then
    let [
        Node::Directive {
            directive: Directive::Admonition { classes: boxed, .. },
            ..
        },
        Node::Directive {
            directive: Directive::Image(block),
            ..
        },
        Node::Paragraph { content, .. },
    ] = nodes.as_slice()
    else {
        panic!("three blocks: {nodes:?}");
    };
    let [_, InlineNode::InlineImage(inline)] = content.as_slice() else {
        panic!("an image within text: {content:?}");
    };
    assert_eq!(*boxed, ["foo-bar"]);
    assert_eq!(block.classes, ["foo-bar", "a"]);
    assert_eq!(inline.classes, ["foo-bar"]);
}

#[test]
fn test_a_class_that_no_name_is_left_of_is_reported() {
    for (html, column) in [
        ("<div class=\"admonition [1]\">a</div>\n", 6),
        ("<img src=a.png class=\"[1]\">\n", 16),
        ("a <img src=a.png class=\"[1]\">\n", 18),
    ] {
        // When
        let reported = extended_reported(html);

        // Then
        assert_eq!(reported, [("attribute.invalid-value", 1, column)], "{html}");
    }
}
