//! Transitions at the edges of included text, which the document around it
//! decides about.

use rinx_ast::{DiagnosticCode, Domain};

use super::test_support::{FakeFiles, codes, parse_at, places};
use crate::context::{ParseCtx, SplicedText};

/// Files that are only a transition, start with one, and end with one.
const FILES: &[(&str, &str)] = &[
    ("only.txt", "----\n"),
    ("first.txt", "----\n\nb\n"),
    ("last.txt", "b\n\n----\n"),
    ("section.txt", "B\n=\n\nb\n\n----\n"),
];

#[test]
fn test_a_transition_at_the_edge_of_a_file_is_fine_within_the_document() {
    for file in ["only.txt", "first.txt", "last.txt"] {
        for (path, include) in [
            ("a.rst", format!(".. include:: {file}\n")),
            ("a.md", format!("```{{include}} {file}\n```\n")),
        ] {
            // Given
            let text = format!("a\n\n{include}\nc\n");

            // When
            let document = parse_at(path, FILES, &text).document;

            // Then
            assert_eq!(codes(&document), [], "{text}");
        }
    }
}

#[test]
fn test_a_transition_of_a_file_is_reported_at_the_edge_of_the_document() {
    // Given
    let start = DiagnosticCode::TransitionAtDocumentStart;
    let end = DiagnosticCode::TransitionAtDocumentEnd;
    let adjacent = DiagnosticCode::TransitionAdjacent;
    let include = ".. include:: only.txt\n";
    let cases = [
        ("a.rst", format!("{include}\na\n"), start),
        ("a.rst", format!("a\n\n{include}"), end),
        ("a.rst", format!("a\n\n{include}{include}\na\n"), adjacent),
        ("a.rst", format!("A\n=\n\n{include}\na\n"), start),
        ("a.rst", format!(":b: c\n\nA\n=\n\n{include}\na\n"), start),
        (
            "a.md",
            "---\nb: c\n---\n\n# A\n\n```{include} only.txt\n```\n\na\n".to_string(),
            start,
        ),
    ];

    for (path, text, code) in cases {
        // When
        let document = parse_at(path, FILES, &text).document;

        // Then
        assert_eq!(places(&document), [(code, "only.txt", 1, 1)], "{text}");
    }
}

#[test]
fn test_a_file_with_a_parser_ends_a_section_with_its_transition() {
    // Given
    let include = "A\n=\n\n.. include:: section.txt\n   :parser: rst\n";
    let below = ["", "\nc\n", "\n----\n\nc\n"];

    // When
    let codes = below.map(|below| {
        let text = format!("{include}{below}");
        codes(&parse_at("a.rst", FILES, &text).document)
    });

    // Then
    assert_eq!(
        codes,
        [
            vec![DiagnosticCode::TransitionAtDocumentEnd],
            vec![],
            vec![DiagnosticCode::TransitionAdjacent],
        ]
    );
}

#[test]
fn test_the_prolog_and_epilog_are_elements_of_the_document() {
    // Given
    let loader = FakeFiles::with(FILES);
    let spliced = |name, text| SplicedText { name, text };
    let codes_in = |prolog, text, epilog| {
        let ctx = ParseCtx::new(Domain::Py, &loader)
            .with_prolog(spliced("prolog.rst", prolog))
            .with_epilog(spliced("epilog.rst", epilog));
        codes(&crate::parse("a.rst", text, &ctx).document)
    };

    // When / Then
    for element in [".. c\n", ".. |a| replace:: b\n", "b\n"] {
        assert_eq!(codes_in(element, "----\n\na\n", ""), [], "{element}");
        assert_eq!(codes_in("", "a\n\n----\n", element), [], "{element}");
    }
    assert_eq!(
        codes_in("a\n\n----\n", "----\n\na\n", ""),
        [DiagnosticCode::TransitionAdjacent]
    );
}

#[test]
fn test_fields_left_out_of_a_file_in_another_format_are_an_element() {
    // Given
    let files = [
        ("line.rst", ":a: b\n\n----\n\nc\n"),
        ("fields.rst", ":a: b\n"),
        ("titled.rst", ":a: b\n\nA\n=\n\n----\n\nc\n"),
        ("line.md", "---\na: b\n---\n\n----\n\nc\n"),
    ];
    let rst = |file| format!("```{{include}} {file}\n:parser: rst\n```\n");
    let start = DiagnosticCode::TransitionAtDocumentStart;

    for above in ["", "# T\n\n"] {
        let places_in = |below: &str| {
            let document = parse_at("a.md", &files, &format!("{above}{below}")).document;
            places(&document)
                .into_iter()
                .map(|(code, file, line, _)| (code, file.to_string(), line))
                .collect::<Vec<_>>()
        };

        // When / Then
        assert_eq!(places_in(&rst("line.rst")), [], "{above}");
        let below_file = format!("{}\n***\n\nc\n", rst("fields.rst"));
        assert_eq!(places_in(&below_file), [], "{above}");
        // Below the title of the file, or below front matter, which MyST-Parser
        // leaves out itself, it is at the start.
        assert_eq!(
            places_in(&rst("titled.rst")),
            [(start, "titled.rst".to_string(), 6)],
            "{above}"
        );
        assert_eq!(
            places_in("```{include} line.md\n```\n"),
            [(start, "line.md".to_string(), 5)],
            "{above}"
        );
    }
}
