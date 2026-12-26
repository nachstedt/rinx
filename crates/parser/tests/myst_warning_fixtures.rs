//! What rinx reports of Markdown, compared with what `MyST-Parser` reports in
//! its own tests. `tests/myst/README.md` says where they are from.
//!
//! Compared are the lines, since the two name and word problems otherwise.

use std::collections::BTreeSet;

use rinx_parser::{ParseCtx, parse};

const WARNINGS: &str = include_str!("myst/reporter_warnings.md");

/// The cases reported on other lines, and why.
const DIFFERENT: &[(&str, &str)] = &[
    (
        "Missing Reference:",
        "reported by the index, which knows all pages",
    ),
    ("Bad Front Matter:", FRONT_MATTER),
    ("Unknown Front Matter myst key:", FRONT_MATTER),
    ("Invalid Front Matter myst key:", FRONT_MATTER),
    ("Bad HTML Meta", FRONT_MATTER),
    (
        "duplicate footnote definition",
        "#708, so that each footnote is reported",
    ),
    ("directive bad-option-value", CLASS),
    ("directive option warnings in yaml block", CLASS),
    ("directive option warnings in colon block", CLASS),
];

const FRONT_MATTER: &str = "reported on its own line, not the first of the page";

const CLASS: &str = "a class is taken as written, also one docutils refuses, as in \
                     reStructuredText";

/// The title, the text and the reports of each case in `file`.
fn cases(file: &str) -> Vec<(&str, &str, &str)> {
    let parts: Vec<_> = file.trim_end().split("\n.\n").collect();
    let (cases, _) = parts.as_chunks::<3>();
    cases
        .iter()
        .map(|[title, text, reports]| (title.trim(), *text, *reports))
        .collect()
}

/// The line of each of `reports`, which docutils writes as `<string>:1: (…`.
fn expected_lines(reports: &str) -> BTreeSet<u32> {
    let lines = reports.lines();
    lines
        .filter_map(|report| report.strip_prefix("<string>:")?.split_once(':'))
        .map(|(line, _)| line.parse().unwrap_or_default())
        .collect()
}

/// The line of each problem rinx finds in the Markdown `text`.
fn reported_lines(text: &str) -> BTreeSet<u32> {
    let parsed = parse("index.md", text, &ParseCtx::default());
    let diagnostics = parsed.document.diagnostics.iter();
    diagnostics
        .map(|found| found.span.map_or(0, |span| span.start.line))
        .collect()
}

#[test]
fn test_problems_are_reported_on_the_lines_myst_parser_names() {
    // Given
    let cases = cases(WARNINGS);
    let titles: BTreeSet<_> = cases.iter().map(|(title, ..)| *title).collect();
    for (title, _) in DIFFERENT {
        assert!(titles.contains(title), "no case is called {title}");
    }

    for (title, text, reports) in cases {
        // When
        let (expected, found) = (expected_lines(reports), reported_lines(text));

        // Then
        let is_listed = DIFFERENT.iter().any(|(listed, _)| *listed == title);
        assert_eq!(
            expected != found,
            is_listed,
            "{title}: {expected:?} and {found:?}"
        );
    }
}

#[test]
fn test_expected_lines_reads_the_reports_alone() {
    // Given
    let reports = "<string>:2: (ERROR/3) a: 7\n\n.. b::\n<string>:: (ERROR/3) c";

    // When / Then
    assert_eq!(expected_lines(reports), BTreeSet::from([0, 2]));
}
