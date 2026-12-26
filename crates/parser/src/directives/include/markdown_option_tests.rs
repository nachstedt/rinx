//! The options that `{include}` has in Markdown alone.

use rinx_ast::{DiagnosticCode, Directive, InlineNode, Node, walk_nodes};

use super::test_support::{codes, headings, inlines, parse_at, parse_document, parse_markdown};

/// The paths of the images and the destinations of the links in `document`.
fn destinations(document: &rinx_ast::Document) -> Vec<String> {
    inlines(document)
        .into_iter()
        .filter_map(|node| match node {
            InlineNode::InlineImage(image) => Some(image.uri.as_written().to_string()),
            InlineNode::MarkdownLink(link) => Some(link.target.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn test_the_options_of_markdown_are_unknown_in_rst() {
    // Given
    let files = [("part.txt", "Text.\n")];
    let options = "   :heading-offset: 1\n   :relative-images:\n   :relative-docs: .\n";

    // When
    let document = parse_document(&files, &format!(".. include:: part.txt\n{options}"));

    // Then
    assert_eq!(
        codes(&document),
        [DiagnosticCode::DirectiveUnknownOption; 3]
    );
}

#[test]
fn test_a_heading_offset_is_added_in_the_file_alone() {
    // Given
    let files = [
        (
            "part.md",
            "# Part\n\n## Detail\n\n```{include} inner.md\n```\n",
        ),
        ("inner.md", "# Inner\n"),
    ];
    let page = "# Page\n\n```{include} part.md\n:heading-offset: 1\n```\n\n# Next\n";

    // When
    let document = parse_markdown(&files, page);

    // Then the file in the file has no offset, as in MyST-Parser
    let expected = [
        (1, "Page"),
        (2, "Part"),
        (3, "Detail"),
        (1, "Inner"),
        (1, "Next"),
    ];
    assert_eq!(
        headings(&document),
        expected.map(|(level, text)| (level, text.to_string()))
    );
    assert_eq!(codes(&document), []);
}

#[test]
fn test_a_heading_offset_leaves_what_a_fence_holds_alone() {
    // Given headings that start no section, of which those of one `#` get a slug
    let settings = "---\nmyst: {enable_extensions: [colon_fence], heading_anchors: 1}\n---\n";
    let page = format!("{settings}```{{include}} part.md\n:heading-offset: 1\n```\n");
    let has_slug = |part: &str| {
        let document = parse_markdown(&[("part.md", part)], &page);
        let mut slugs = Vec::new();
        walk_nodes(&document.nodes, &mut |node| {
            if let Node::Directive {
                directive: Directive::Rubric(rubric),
                ..
            } = node
            {
                slugs.push(rubric.slug.is_some());
            }
        });
        slugs
    };

    // When / Then
    assert_eq!(has_slug("> # a\n"), [false]);
    assert_eq!(has_slug(":::name\n# a\n:::\n"), [true]);
    assert_eq!(has_slug("```{note}\n# a\n```\n"), [true]);
}

#[test]
fn test_a_heading_offset_beyond_all_levels_is_no_overflow() {
    // Given
    let files = [("part.md", "###### Part\n")];

    for offset in ["250", "99999999"] {
        // When
        let page = format!("```{{include}} part.md\n:heading-offset: {offset}\n```\n");
        let document = parse_markdown(&files, &page);

        // Then
        assert_eq!(headings(&document), [(1, "Part".to_string())]);
        assert_eq!(codes(&document), [DiagnosticCode::HeadingLevelSkipped]);
    }
}

#[test]
fn test_a_wrong_heading_offset_is_reported_and_ignored() {
    // Given
    let files = [("part.md", "# Part\n")];

    for (offset, code) in [
        ("-1", DiagnosticCode::DirectiveInvalidOptionValue),
        ("x", DiagnosticCode::DirectiveInvalidOptionValue),
        ("", DiagnosticCode::DirectiveEmptyOptionValue),
    ] {
        // When
        let page = format!("```{{include}} part.md\n:heading-offset: {offset}\n```\n");
        let document = parse_markdown(&files, &page);

        // Then
        assert_eq!(headings(&document), [(1, "Part".to_string())]);
        assert_eq!(codes(&document), [code]);
    }
}

#[test]
fn test_paths_are_those_of_the_page_without_an_option() {
    // Given
    let files = [("sub/part.md", "![](a.png) [](./b.md)\n")];

    // When
    let document = parse_markdown(&files, "```{include} sub/part.md\n```\n");

    // Then
    assert_eq!(destinations(&document), ["a.png", "./b.md"]);
}

#[test]
fn test_relative_images_start_from_the_file() {
    // Given
    let part = "![](a.png) ![](../b.png) ![](/c.png) ![](https://x.example/d.png) [](e.md)\n\n\
                ```{image} f.png\n```\n";
    let files = [("shared/part.md", part)];
    let page = "```{include} ../shared/part.md\n:relative-images:\n```\n\n![](g.png)\n";

    // When
    let document = parse_at("team/guide.md", &files, page).document;

    // Then
    assert_eq!(
        destinations(&document),
        [
            "../shared/a.png",
            "../b.png",
            "/c.png",
            "https://x.example/d.png",
            "e.md",
            "g.png"
        ]
    );
    // That of a directive is found from the page, as in MyST-Parser.
    assert!(format!("{:?}", document.nodes).contains("Document(\"f.png\")"));
}

#[test]
fn test_relative_docs_moves_the_links_with_the_prefix() {
    // Given
    let part = "[a](./b.md#c) [d](other.md) [e](#f) [g](project:./h.md) [i](path:./j.txt) \
                [k](https://x.example/) [l](./m%20n.md) ![](./o.png)\n";
    let files = [("shared/part.md", part)];
    let page = "```{include} shared/part.md\n:relative-docs: ./\n```\n";

    // When
    let document = parse_markdown(&files, page);

    // Then
    assert_eq!(
        destinations(&document),
        [
            "shared/b.md#c",
            "other.md",
            "#f",
            "shared/h.md",
            "shared/j.txt",
            "shared/m n.md",
            "./o.png"
        ]
    );
}

#[test]
fn test_a_file_in_a_file_keeps_or_replaces_where_paths_start() {
    // Given
    let outer = "```{include} deep/plain.md\n```\n\n\
                 ```{include} deep/own.md\n:relative-images:\n```\n\n![](outer.png)\n";
    let files = [
        ("sub/outer.md", outer),
        ("sub/deep/plain.md", "![](plain.png)\n"),
        ("sub/deep/own.md", "![](own.png)\n"),
    ];

    // When
    let document = parse_markdown(
        &files,
        "```{include} sub/outer.md\n:relative-images:\n```\n\n![](page.png)\n",
    );

    // Then
    assert_eq!(
        destinations(&document),
        [
            "sub/plain.png",
            "sub/deep/own.png",
            "sub/outer.png",
            "page.png"
        ]
    );
}

#[test]
fn test_rst_in_between_ends_what_an_include_says_about_paths() {
    // Given Markdown in RST in Markdown
    let files = [
        ("sub/a.md", "```{include} b.rst\n:parser: rst\n```\n"),
        ("sub/b.rst", ".. include:: c.md\n   :parser: myst\n"),
        ("sub/c.md", "![](c.png)\n"),
    ];

    // When
    let document = parse_markdown(&files, "```{include} sub/a.md\n:relative-images:\n```\n");

    // Then
    assert_eq!(destinations(&document), ["c.png"]);
}

#[test]
fn test_moving_a_file_whose_paths_are_moved_changes_only_places() {
    // Given one text included from two lines
    let files = [("sub/part.md", "# A\n\n![](a.png) {nope}`x`\n")];
    let page = "```{include} sub/part.md\n:relative-images:\n:heading-offset: 1\n```\n";
    let below = format!("% a comment\n\n\n{page}");

    // When
    let above = parse_markdown(&files, page);
    let below = parse_markdown(&files, &below);

    // Then
    assert_eq!(above.nodes[..], below.nodes[1..]);
}
