//! Files included again: cycles, the depth limit and the total.

use std::time::{Duration, Instant};

use rinx_ast::{DiagnosticCode, Domain, FileId};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::code_block::Clip;
use crate::directives::invocation::ParseState;
use crate::directives::rst_block::test_invocation;
use crate::include_stack::IncludedPart;
use crate::section_levels::SectionLevels;

use super::interpret::{MAX_DEPTH, SPEC, interpret_include, refuse_open_part};
use super::test_support::{
    FakeFiles, code_block_content, code_block_content_at, codes, paragraphs, parse_at,
    parse_document,
};

#[test]
fn test_a_file_that_includes_itself_is_reported_as_a_cycle() {
    // Given
    let document = parse_document(
        &[("loop.rst", "Text.\n\n.. include:: loop.rst\n")],
        ".. include:: loop.rst\n",
    );

    // Then — reported once, at the point the chain closes
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
}

#[test]
fn test_a_file_may_include_another_part_of_itself() {
    // Given a file whose first part includes its second
    let file = "P1\n\n.. include:: part.txt\n   :start-after: TWO\n\n.. ENDONE\n\n.. TWO\n\nP2\n";

    // When
    let document = parse_document(
        &[("part.txt", file)],
        ".. include:: part.txt\n   :end-before: ENDONE\n",
    );

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(paragraphs(&document.nodes), ["P1", "P2"]);
}

#[test]
fn test_a_part_that_includes_itself_is_reported_as_a_cycle() {
    // Given a part included whole, then by its start line again and again
    let document = parse_document(
        &[(
            "loop.rst",
            "Text.\n\n.. include:: loop.rst\n   :start-line: 0\n",
        )],
        ".. include:: loop.rst\n",
    );

    // Then — as docutils, which compares the options as written
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
    assert_eq!(paragraphs(&document.nodes), ["Text.", "Text."]);
}

#[test]
fn test_a_file_may_show_itself() {
    for option in [":literal:", ":code: rst"] {
        // Given
        let file = format!("Example:\n\n.. include:: lit.txt\n   {option}\n");

        // When
        let document = parse_document(&[("lit.txt", &file)], ".. include:: lit.txt\n");

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(code_block_content_at(&document, 1), file.trim_end());
    }
}

#[test]
fn test_a_file_including_one_part_after_another_stops_at_the_depth_limit() {
    // Given a file whose every part is an include of the part below it
    let file = (1..=40)
        .map(|part| {
            let start = part * 4;
            let end = start + 3;
            format!(".. include:: deep.txt\n   :start-line: {start}\n   :end-line: {end}\n\n")
        })
        .collect::<Vec<_>>()
        .concat();

    // When
    let document = parse_document(
        &[("deep.txt", &file)],
        ".. include:: deep.txt\n   :end-line: 3\n",
    );

    // Then
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeDepthExceeded]);
}

#[test]
fn test_a_file_shown_below_the_depth_limit_is_still_shown() {
    // Given a chain of the greatest depth, whose last file shows another
    let mut files: Vec<(String, String)> = (0..MAX_DEPTH - 1)
        .map(|index| {
            (
                format!("f{index}.rst"),
                format!(".. include:: f{}.rst\n", index + 1),
            )
        })
        .collect();
    files.push((
        format!("f{}.rst", MAX_DEPTH - 1),
        ".. include:: end.txt\n   :literal:\n".to_string(),
    ));
    files.push(("end.txt".to_string(), "Shown.\n".to_string()));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();

    // When
    let document = parse_document(&files, ".. include:: f0.rst\n");

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(code_block_content(&document), "Shown.");
}

#[test]
fn test_a_document_including_all_of_itself_is_refused_at_once() {
    // Given
    let text = "Text.\n\n.. include:: guide.rst\n";

    // When
    let document = parse_document(&[("guide.rst", text)], text);

    // Then — its text is not repeated, and the problem is in the document
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
    assert_eq!(paragraphs(&document.nodes), ["Text."]);
    let span = document.diagnostics[0].span.expect("positioned");
    assert_eq!(span.file, None);
}

#[test]
fn test_a_cycle_message_names_the_whole_chain() {
    // Given two files including each other
    let document = parse_document(
        &[
            ("a.rst", ".. include:: b.rst\n"),
            ("b.rst", ".. include:: a.rst\n"),
        ],
        ".. include:: a.rst\n",
    );

    // Then — the offending edit may be in either link, so both are named
    let message = &document.diagnostics[0].message;
    assert!(message.contains("a.rst -> b.rst -> a.rst"), "{message}");
}

#[test]
fn test_a_cycle_through_files_of_both_formats_is_reported() {
    // Given two files including each other, each read in its own format
    let files = [
        (
            "a.md",
            "A\n\n```{include} b.rst\n:parser: rst\n```\n\n\
             ```{eval-rst}\n.. include:: b.rst\n```\n",
        ),
        ("b.rst", "B\n\n.. include:: a.md\n   :parser: myst\n"),
    ];

    for (page, text) in [
        ("guide.rst", ".. include:: a.md\n   :parser: myst\n"),
        ("guide.md", "```{include} a.md\n```\n"),
    ] {
        // When
        let document = parse_at(page, &files, text).document;

        // Then — once for each way from one to the other
        assert_eq!(codes(&document), [DiagnosticCode::IncludeCycle; 2]);
        assert_eq!(paragraphs(&document.nodes), ["A", "B", "B"]);
        let message = &document.diagnostics[0].message;
        assert!(message.contains("a.md -> b.rst -> a.md"), "{message}");
    }
}

#[test]
fn test_a_page_included_by_a_file_of_the_other_format_is_a_cycle() {
    // Given
    let text = "A\n\n```{include} b.rst\n:parser: rst\n```\n";
    let files = [
        ("guide.md", text),
        ("b.rst", "B\n\n.. include:: guide.md\n   :parser: myst\n"),
    ];

    // When
    let document = parse_at("guide.md", &files, text).document;

    // Then
    assert_eq!(codes(&document), [DiagnosticCode::IncludeCycle]);
    assert_eq!(paragraphs(&document.nodes), ["A", "B"]);
}

#[test]
fn test_files_of_alternating_formats_stop_at_the_depth_limit() {
    // Given a chain one file longer than allowed
    let files: Vec<(String, String)> = (0..=MAX_DEPTH)
        .map(|index| {
            let next = index + 1;
            if index % 2 == 0 {
                let text = format!("```{{include}} f{next}.rst\n:parser: rst\n```\n");
                (format!("f{index}.md"), text)
            } else {
                let text = format!(".. include:: f{next}.md\n   :parser: myst\n");
                (format!("f{index}.rst"), text)
            }
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();

    // When
    let document = parse_at("guide.md", &files, "```{include} f0.md\n```\n").document;

    // Then
    assert_eq!(codes(&document), [DiagnosticCode::IncludeDepthExceeded]);
}

#[test]
fn test_including_the_same_file_twice_side_by_side_is_not_a_cycle() {
    // Given — a fragment used twice is ordinary, and only *nesting* loops
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n\n.. include:: shared.rst\n",
    );

    // Then
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    assert_eq!(paragraphs(&document.nodes).len(), 2);
}

#[test]
fn test_refuse_open_part_refuses_only_a_part_being_included() {
    // Given a context with one part open
    let loader = FakeFiles::with(&[]);
    let base = ParseCtx::new(Domain::Py, &loader);
    let whole = |file: &str| IncludedPart {
        file: file.to_string(),
        clip: Clip::default(),
    };
    let stack = [whole("a.rst")];
    let ctx = base.included(FileId::new(0), "a.rst", &stack);

    // When
    let open = refuse_open_part(&whole("a.rst"), "x", &ctx);
    let other = refuse_open_part(&whole("b.rst"), "x", &ctx);

    // Then
    assert_eq!(open.as_deref(), Some("'x' includes itself: a.rst -> a.rst"));
    assert_eq!(other, None);
}

#[test]
fn test_a_file_is_read_once_however_often_it_is_named() {
    // Given
    let files = [("part.txt", "a,b\n")];
    let pages = [
        ("guide.rst", ".. include:: part.txt\n\n"),
        (
            "guide.rst",
            ".. literalinclude:: part.txt\n   :diff: part.txt\n\n",
        ),
        ("guide.rst", ".. csv-table::\n   :file: part.txt\n\n"),
        ("guide.md", "```{include} part.txt\n```\n\n"),
        ("guide.md", "```{literalinclude} part.txt\n```\n\n"),
        ("guide.md", "```{csv-table}\n:file: part.txt\n```\n\n"),
    ];

    for (page, directive) in pages {
        let loader = FakeFiles::of_document(page, &files);
        let ctx = ParseCtx::new(Domain::Py, &loader);

        // When
        let document = crate::parse(page, &directive.repeat(3), &ctx).document;

        // Then
        assert_eq!(codes(&document), [], "{directive}");
        assert_eq!(document.nodes.len(), 3, "{directive}");
        assert_eq!(loader.loads(), 1, "{directive}");
    }
}

#[test]
fn test_a_refused_include_takes_no_time_for_the_text_of_the_file() {
    // Given a long page that includes itself once, and one that does so often.
    // The tabs make it slow to prepare.
    let long = format!("..\n{}\n", "\ta\tb\tc\td\n".repeat(5_000));
    let pages = [1, 100].map(|count| long.clone() + &".. include:: guide.rst\n\n".repeat(count));
    let mut shortest = [Duration::MAX; 2];

    // When — both are parsed in turn, so that a load on the machine meets both.
    // There are more rounds while a load may be to blame.
    for round in 0..20 {
        if round >= 3 && shortest[1] < shortest[0] * 8 {
            break;
        }
        for (page, shortest) in pages.iter().zip(&mut shortest) {
            let files = [("guide.rst", page.as_str())];
            let start = Instant::now();
            let document = parse_document(&files, page);
            *shortest = start.elapsed().min(*shortest);
            assert!(!document.diagnostics.is_empty());
        }
    }

    // Then — preparing the text for each include takes thirty times as long
    let [once, often] = shortest;
    assert!(often < once * 8, "{once:?} and {often:?}");
}

#[test]
fn test_too_much_repeated_text_is_refused() {
    // Given a file included before, by a page that has used up its budget
    let loader = FakeFiles::with(&[("part.txt", "Text.\n")]);
    let ctx = ParseCtx::new(Domain::Py, &loader);
    let mut diagnostics = Diagnostics::default();
    diagnostics.intern_source_file("part.txt");
    while diagnostics.spend_include_budget("part.txt", 0) {}
    let invocation = test_invocation("include", &SPEC, "part.txt", &[], &mut diagnostics, &ctx);

    // When
    let mut state = ParseState {
        section_levels: &mut SectionLevels::default(),
        diagnostics: &mut diagnostics,
    };
    let nodes = interpret_include(&invocation, &mut state);

    // Then
    assert_eq!(nodes.len(), 1);
    let codes: Vec<_> = diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [DiagnosticCode::IncludeTotalExceeded]);
}
