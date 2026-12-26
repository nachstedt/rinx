//! In which section a page goes on behind a text it embeds: a file read with a
//! parser of its own, or an `{eval-rst}`.

use rinx_ast::{Node, inline_plain_text};

use super::test_support::parse_at;

/// The nodes of the page at `path`: a heading as its level and title, the end of
/// an embedded text as the level it goes back to and the place it is recorded
/// at, and anything else as a dot.
fn shape(path: &str, files: &[(&str, &str)], text: &str) -> String {
    let parsed = parse_at(path, files, text);
    let line = |node: &Node| {
        let span = parsed.source_map.block_lines(node.block()?)?;
        Some((span.file.is_some(), span.start.line))
    };
    let shown = parsed.document.nodes.iter().map(|node| match node {
        Node::Heading { level, text, .. } => format!("{level}{}", inline_plain_text(text)),
        Node::SectionEnd { level, .. } => match line(node) {
            Some((false, line)) => format!("back to {level} at {line}"),
            Some((true, line)) => format!("back to {level} at {line} of a file"),
            None => panic!("the end is placed"),
        },
        _ => ".".to_string(),
    });
    shown.collect::<Vec<_>>().join(", ")
}

#[test]
fn test_a_page_goes_on_in_the_section_around_a_file_with_a_parser() {
    // Given
    let files = [
        ("part.md", "# A\n\n## B\n\nText.\n\n"),
        ("part.rst", "A\n=\n\nB\n-\n\nText.\n\n"),
    ];
    let rst = "P\n=\n\nS\n-\n\n.. include:: part.md\n   :parser: myst\n\nMore.\n";
    let markdown = "# P\n\n## S\n\n```{include} part.rst\n:parser: rst\n```\n\nMore.\n";

    // When / Then
    let expected = |line| format!("1P, 2S, 3A, 4B, ., back to 2 at {line} of a file, .");
    assert_eq!(shape("guide.rst", &files, rst), expected(5));
    assert_eq!(shape("guide.md", &files, markdown), expected(7));
    let rst = rst.replace("part.md", "part.rst").replace("myst", "rst");
    assert_eq!(shape("guide.rst", &files, &rst), expected(7));
}

#[test]
fn test_a_page_goes_on_in_the_section_around_an_eval_rst() {
    // Given — at the top, at the end of the page, and below no heading
    let embedded = "```{eval-rst}\nA\n=\n\nText.\n\n```\n";
    for (before, after, expected) in [
        ("# P\n\n", "\nMore.\n", "1P, 2A, ., back to 1 at 7, ."),
        ("# P\n\n", "", "1P, 2A, ., back to 1 at 7"),
        ("", "\nMore.\n", "1A, ., back to 0 at 5, ."),
        // A heading of the page ends them as well.
        ("# P\n\n", "\n## S\n", "1P, 2A, ., back to 1 at 7, 2S"),
    ] {
        // When
        let found = shape("guide.md", &[], &format!("{before}{embedded}{after}"));

        // Then
        assert_eq!(found, expected, "{before}{after}");
    }
}

#[test]
fn test_a_text_leaving_no_section_open_has_no_end() {
    // Given
    let files = [("part.md", "# A\n"), ("part.rst", "A\n~\n")];

    // When / Then
    for (page, expected) in [
        // No heading, one in a quote, and none at all.
        ("# P\n\n```{eval-rst}\nText.\n```\n", "1P, ."),
        ("# P\n\n> ```{eval-rst}\n> A\n> =\n> ```\n", "1P, ."),
        ("# P\n\n```{eval-rst}\n```\n", "1P"),
        // MyST-Parser goes on in the last section of Markdown in Markdown.
        (
            "# P\n\n```{include} part.md\n:parser: myst\n```\n\nT.\n",
            "1P, 1A, .",
        ),
    ] {
        assert_eq!(shape("guide.md", &files, page), expected, "{page}");
    }
    let rst = "P\n=\n\n.. include:: part.rst\n\nT.\n";
    assert_eq!(shape("guide.rst", &files, rst), "1P, 2A, .");
}

#[test]
fn test_embedded_texts_in_one_another_each_go_back_to_their_own_section() {
    // Given
    let inner = "```{eval-rst}\nC\n=\n\nD\n-\n```\n";
    let nested = format!("# A\n\n## B\n\n{inner}\nIn B.\n\n# E\n");
    let only = format!("Text.\n\n{inner}");
    let files = [("nested.md", nested.as_str()), ("only.md", only.as_str())];
    let page = |file: &str| format!("P\n=\n\n.. include:: {file}\n   :parser: myst\n\nIn P.\n");

    // When / Then
    assert_eq!(
        shape("guide.rst", &files, &page("nested.md")),
        "1P, 2A, 3B, 4C, 5D, back to 3 at 10 of a file, ., 2E, back to 1 at 15 of a file, ."
    );
    // The inner one has gone back as far as the outer one would.
    assert_eq!(
        shape("guide.rst", &files, &page("only.md")),
        "1P, ., 2C, 3D, back to 1 at 8 of a file, ."
    );
}

#[test]
fn test_a_transition_may_follow_an_embedded_text() {
    // Given one whose last node is a heading
    let page = "# P\n\n```{eval-rst}\nA\n=\n```\n\n---\n\nText.\n";

    // When
    let document = parse_at("guide.md", &[], page).document;

    // Then
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}
