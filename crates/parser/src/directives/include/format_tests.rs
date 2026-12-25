//! Files of one format included in a page of the other, by `:parser:`.

use rinx_ast::{
    DiagnosticCode, Domain, HyperlinkTarget, IncludeSite, InlineNode, Node, is_suppressed,
};

use super::test_support::{
    FakeFiles, codes, headings, inlines, paragraphs, parse_at, parse_document, parse_markdown,
    places,
};
use crate::context::ParseCtx;
use crate::parser_config::load_parser_config;

#[test]
fn test_a_file_is_read_in_the_format_of_the_page_without_a_parser() {
    // Given a file of the other format each time
    let files = [("part.md", "# *A*\n"), ("part.rst", "# *B*\n")];

    // When
    let in_rst = parse_document(&files, ".. include:: part.md\n");
    let in_markdown = parse_markdown(&files, "```{include} part.rst\n```\n");

    // Then
    assert!(headings(&in_rst).is_empty());
    assert_eq!(headings(&in_markdown), [(1, "B".to_string())]);
}

#[test]
fn test_a_parser_says_the_format_of_the_file() {
    // Given
    let files = [
        ("part.txt", "# *A*\n\nSome `code`.\n"),
        ("rst.txt", "*B*\n===\n\nSome ``code``.\n"),
    ];

    // When
    let in_rst = parse_document(&files, ".. include:: part.txt\n   :parser: myst\n");
    let in_markdown = parse_markdown(&files, "```{include} rst.txt\n:parser: rst\n```\n");

    // Then
    assert_eq!(headings(&in_rst), [(1, "A".to_string())]);
    assert_eq!(headings(&in_markdown), [(1, "B".to_string())]);
    for document in [&in_rst, &in_markdown] {
        assert_eq!(codes(document), []);
        assert!(inlines(document).contains(&&InlineNode::Literal("code".to_string())));
    }
}

#[test]
fn test_an_unknown_parser_is_reported_and_the_format_of_the_page_kept() {
    // Given
    let files = [("part.txt", "Some *text*.\n")];

    // When
    let in_rst = parse_document(&files, ".. include:: part.txt\n   :parser: xml\n");
    let in_markdown = parse_markdown(&files, "```{include} part.txt\n:parser: xml\n```\n");

    // Then
    for document in [&in_rst, &in_markdown] {
        assert_eq!(codes(document), [DiagnosticCode::IncludeUnknownParser]);
        assert_eq!(document.diagnostics[0].span.unwrap().start.line, 2);
        assert_eq!(paragraphs(&document.nodes).len(), 1);
    }
}

#[test]
fn test_headings_of_a_file_with_a_parser_lie_below_the_section_around() {
    // Given files whose first titles look like those of the page
    let markdown = [("part.md", "# Part\n\n## Detail\n")];
    let rst = [("part.rst", "Part\n====\n\nDetail\n------\n")];
    let page = "Page\n====\n\nOne\n---\n\n.. include:: part.md\n   :parser: myst\n\nTwo\n---\n";
    let markdown_page = "# Page\n\n## One\n\n```{include} part.rst\n:parser: rst\n```\n\n## Two\n";
    let expected = [
        (1, "Page"),
        (2, "One"),
        (3, "Part"),
        (4, "Detail"),
        (2, "Two"),
    ]
    .map(|(level, text)| (level, text.to_string()));

    // When
    let in_rst = parse_document(&markdown, page);
    let in_markdown = parse_markdown(&rst, markdown_page);
    let rst_in_rst = parse_document(
        &rst,
        &page.replace("part.md", "part.rst").replace("myst", "rst"),
    );

    // Then
    for document in [&in_rst, &in_markdown, &rst_in_rst] {
        assert_eq!(headings(document), expected);
        assert_eq!(codes(document), []);
    }
}

#[test]
fn test_a_file_starting_with_a_deeper_heading_is_reported_in_the_file() {
    // Given
    let files = [("part.md", "text\n\n## Part\n")];

    // When
    let document = parse_document(
        &files,
        "Page\n====\n\n.. include:: part.md\n   :parser: myst\n",
    );

    // Then
    assert_eq!(headings(&document)[1], (2, "Part".to_string()));
    assert_eq!(
        places(&document),
        [(DiagnosticCode::HeadingLevelSkipped, "part.md", 3, 1)]
    );
}

#[test]
fn test_a_heading_below_an_object_does_not_deepen_the_section_after_it() {
    // Given an object with a section of its own
    let files = [("part.md", "# Part\n")];
    let page = "Page\n====\n\n.. py:function:: f()\n\n   Notes\n   -----\n\n   Text.\n\n\
                .. include:: part.md\n   :parser: myst\n";

    // When
    let document = parse_document(&files, page);

    // Then
    assert_eq!(headings(&document).last(), Some(&(2, "Part".to_string())));
}

#[test]
fn test_markdown_with_its_own_page_counts_its_headings_with_that() {
    // Given
    let files = [("part.md", "# Part\n")];

    // When the option says what applies anyway
    let document = parse_markdown(
        &files,
        "# Page\n\n```{include} part.md\n:parser: myst\n```\n",
    );

    // Then
    let expected = [(1, "Page".to_string()), (1, "Part".to_string())];
    assert_eq!(headings(&document), expected);
}

#[test]
fn test_metadata_of_a_file_of_the_other_format_is_left_out() {
    // Given
    let files = [
        ("part.md", "---\norphan: true\n---\nText.\n"),
        ("part.rst", ":orphan:\n\nText.\n"),
    ];

    // When
    let in_rst = parse_document(&files, ".. include:: part.md\n   :parser: myst\n");
    let in_markdown = parse_markdown(&files, "```{include} part.rst\n:parser: rst\n```\n");
    let rst_in_rst = parse_document(&files, ".. include:: part.rst\n");

    // Then
    for document in [&in_rst, &in_markdown] {
        assert!(document.metadata.is_empty());
        assert_eq!(paragraphs(&document.nodes), ["Text."]);
        assert_eq!(codes(document), []);
    }
    assert!(rst_in_rst.metadata.contains_key("orphan"));
}

/// The addresses the links of `document` lead to.
fn addresses(document: &rinx_ast::Document) -> Vec<&str> {
    inlines(document)
        .into_iter()
        .filter_map(|node| match node {
            InlineNode::Hyperlink {
                target: HyperlinkTarget::Uri { uri, .. },
                ..
            } => Some(uri.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn test_each_markdown_file_in_a_page_of_the_other_format_has_its_own_link_definitions() {
    // Given two files defining one label
    let files = [
        ("a.md", "[x]\n\n[x]: https://a.example/\n"),
        ("b.md", "[x]\n\n[x]: https://b.example/\n"),
        ("c.md", "[x]\n"),
    ];
    let include = |name: &str| format!(".. include:: {name}.md\n   :parser: myst\n\n");
    let page = ["a", "b", "c"].map(include).concat();

    // When
    let document = parse_document(&files, &page);

    // Then
    assert_eq!(
        addresses(&document),
        ["https://a.example/", "https://b.example/"]
    );
    assert_eq!(codes(&document), []);
}

#[test]
fn test_a_markdown_file_shares_the_link_definitions_of_a_markdown_page() {
    // Given
    let files = [("part.md", "[x] [y]\n\n[y]: https://y.example/\n")];
    let page = "```{include} part.md\n```\n\n[x]: https://x.example/\n";

    // When
    let document = parse_markdown(&files, page);

    // Then
    assert_eq!(
        addresses(&document),
        ["https://x.example/", "https://y.example/"]
    );
}

#[test]
fn test_a_default_role_ends_with_a_file_that_has_a_parser() {
    // Given
    let files = [("part.rst", ".. default-role:: code\n\n`a`\n")];
    let ends_in_code = |document: &rinx_ast::Document| {
        let last = inlines(document).last().map(|node| (*node).clone());
        matches!(last, Some(InlineNode::Literal(_) | InlineNode::Code { .. }))
    };

    // When
    let shared = parse_document(&files, ".. include:: part.rst\n\n`b`\n");
    let own = parse_document(&files, ".. include:: part.rst\n   :parser: rst\n\n`b`\n");

    // Then
    assert!(ends_in_code(&shared));
    assert!(!ends_in_code(&own));
}

#[test]
fn test_a_label_of_an_included_file_is_the_documents_own() {
    // Given
    let files = [
        ("part.md", "(pears)=\n# Pears\n"),
        ("part.rst", ".. _pears:\n\nPears\n=====\n"),
    ];

    // When
    let in_rst = parse_document(&files, ".. include:: part.md\n   :parser: myst\n");
    let in_markdown = parse_markdown(&files, "```{include} part.rst\n:parser: rst\n```\n");

    // Then
    for document in [in_rst, in_markdown] {
        assert!(matches!(
            &document.nodes[..],
            [
                Node::Target { .. },
                Node::Heading { .. },
                Node::SectionEnd { level: 0, .. }
            ]
        ));
    }
}

#[test]
fn test_slugs_are_numbered_across_the_files_of_a_page() {
    // Given one heading in the page and in a file included twice
    let files = [("part.md", "## Pears\n")];
    let include = ".. include:: part.md\n   :parser: myst\n\n";
    let loader = FakeFiles::with(&files);
    let config = load_parser_config("[myst]\nheading_anchors = 2\n").expect("a configuration");
    let ctx = ParseCtx::new(Domain::Py, &loader).with_parser_config(&config);

    // When
    let document = crate::parse("guide.rst", &include.repeat(2), &ctx).document;

    // Then
    let slugs: Vec<&str> = document
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::Heading {
                slug: Some(slug), ..
            } => Some(slug.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(slugs, ["pears", "pears-1"]);
}

#[test]
fn test_a_problem_in_a_nested_file_of_the_other_format_is_reported_there() {
    // Given RST in Markdown in RST, with an unknown role in each
    let files = [
        (
            "sub/a.md",
            "---\nx: 1\n---\n\n> {nope}`a`\n\n```{include} b.rst\n:parser: rst\n```\n\n{nope}`c`\n",
        ),
        ("sub/b.rst", "Text.\n\n\t:nope:`b`\n"),
    ];

    // When
    let parsed = parse_at(
        "guide.rst",
        &files,
        ".. include:: sub/a.md\n   :parser: myst\n\n:nope:`d`\n",
    );

    // Then
    let role = DiagnosticCode::InterpretedUnknownRole;
    assert_eq!(
        places(&parsed.document),
        [
            (role, "sub/a.md", 5, 3),
            (role, "sub/b.rst", 3, 2),
            (role, "sub/a.md", 11, 1),
            (role, "", 4, 1),
        ]
    );
    let sites: Vec<_> = parsed
        .source_map
        .include_sites
        .iter()
        .map(|IncludeSite { directive, file }| {
            let place = directive.expect("a place");
            (place.file.map(rinx_ast::FileId::index), file.index())
        })
        .collect();
    assert_eq!(sites, [(None, 0), (Some(0), 1)]);
}

#[test]
fn test_an_include_in_embedded_rst_is_read_as_rst_or_with_its_parser() {
    // Given
    let files = [("part.md", "# *A*\n"), ("part.rst", "B\n=\n\n:nope:`x`\n")];
    let page = "# Page\n\n```{eval-rst}\n.. include:: part.md\n   :parser: myst\n\n\
                .. include:: part.rst\n```\n\n{nope}`y`\n";

    // When
    let document = parse_markdown(&files, page);

    // Then
    let expected = [(1, "Page"), (2, "A"), (2, "B")].map(|(level, text)| (level, text.to_string()));
    assert_eq!(headings(&document), expected);
    let role = DiagnosticCode::InterpretedUnknownRole;
    assert_eq!(
        places(&document),
        [(role, "part.rst", 4, 1), (role, "", 10, 1)]
    );
}

#[test]
fn test_a_noqa_covers_its_own_file_alone() {
    // Given a comment in the page above the include, and one in the file
    let files = [
        (
            "part.md",
            "{nope}`a`\n\n% noqa: interpreted.unknown-role\n{nope}`b`\n",
        ),
        (
            "part.rst",
            ":nope:`a`\n\n.. noqa: interpreted.unknown-role\n\n:nope:`b`\n",
        ),
    ];

    // When
    let in_rst = parse_document(
        &files,
        ".. noqa: interpreted.unknown-role\n\n.. include:: part.md\n   :parser: myst\n",
    );
    let in_markdown = parse_markdown(
        &files,
        "% noqa: interpreted.unknown-role\n```{include} part.rst\n:parser: rst\n```\n",
    );

    // Then
    for document in [in_rst, in_markdown] {
        let silenced: Vec<bool> = document
            .diagnostics
            .iter()
            .map(|found| is_suppressed(&document.suppressions, found.code, found.span))
            .collect();
        assert_eq!(silenced, [false, true]);
    }
}

#[test]
fn test_a_message_about_a_file_is_spelled_in_its_format() {
    // Given a rubric without a title, which is named in the message
    let files = [
        ("part.md", "```{unknown}\n```\n"),
        ("part.rst", ".. unknown::\n"),
    ];

    // When
    let in_rst = parse_document(&files, ".. include:: part.md\n   :parser: myst\n");
    let in_markdown = parse_markdown(&files, "```{include} part.rst\n:parser: rst\n```\n");

    // Then
    let source = |document: &rinx_ast::Document| format!("{:?}", document.nodes);
    assert!(source(&in_rst).contains("```{unknown}"));
    assert!(source(&in_markdown).contains(".. unknown::"));
}

#[test]
fn test_the_settings_of_a_page_apply_to_the_markdown_in_it() {
    // Given a page that sets them, and files it reaches in several ways
    let files = [
        (
            "part.md",
            "---\nmyst: {disable_syntax: [backticks]}\n---\n*a* `b`\n",
        ),
        ("part.rst", ".. include:: part.md\n   :parser: myst\n"),
    ];
    let settings = "---\nmyst:\n  disable_syntax: [emphasis]\n---\n";
    let page = |body: &str| parse_markdown(&files, &format!("{settings}{body}"));

    // When
    let included = page("```{include} part.md\n```\n");
    let through_rst = page("```{include} part.rst\n:parser: rst\n```\n");
    let embedded = page("```{eval-rst}\n.. include:: part.md\n   :parser: myst\n```\n");

    // Then — not what the file sets, which is reported, and only the library's behind RST
    let has_emphasis = |document: &rinx_ast::Document| {
        assert_eq!(codes(document), [DiagnosticCode::FrontMatterInvalidSetting]);
        assert!(inlines(document).contains(&&InlineNode::Literal("b".to_string())));
        inlines(document)
            .iter()
            .any(|node| matches!(node, InlineNode::Emphasis(_)))
    };
    assert_eq!(
        [&included, &through_rst, &embedded].map(has_emphasis),
        [false, true, true]
    );
}
