//! Options of one directive that contradict each other.
//!
//! Sphinx refuses the whole directive over such a pair, and docutils mostly
//! reads one and says nothing of the other. Here the pair is reported and the
//! directive read as if only one of the two had been written.

use rinx_ast::{Diagnostic, DiagnosticCode};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::options::OptionLine;

/// Two options that cannot apply together, by the names they are written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) struct ConflictingPair {
    /// The option that applies when both are written.
    pub kept: &'static str,
    /// The option that is then ignored.
    pub ignored: &'static str,
}

/// Takes out of `options`, as [`classify_options`] returned them, those one of
/// `pairs` says another written one rules out, reporting each on its own line.
///
/// An option several others rule out is reported once, for the first such pair.
///
/// [`classify_options`]: super::options::classify_options
pub(in crate::directives) fn drop_conflicting_options<'l, O>(
    options: Vec<(O, &'l OptionLine)>,
    pairs: &[ConflictingPair],
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<(O, &'l OptionLine)> {
    let written: Vec<&str> = options.iter().map(|(_, line)| line.name.as_str()).collect();
    options
        .into_iter()
        .filter(|(_, line)| {
            let conflict = pairs
                .iter()
                .find(|pair| pair.ignored == line.name && written.contains(&pair.kept));
            if let Some(pair) = conflict {
                report_conflict(*pair, line, directive, diagnostics, ctx);
            }
            conflict.is_none()
        })
        .collect()
}

/// Reports that `line`, the ignored option of `pair`, has no effect.
fn report_conflict(
    pair: ConflictingPair,
    line: &OptionLine,
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let ConflictingPair { kept, ignored } = pair;
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeConflictingOptions,
        format!("{directive}: cannot use both :{kept}: and :{ignored}:, so :{ignored}: is ignored"),
        ctx.line_span(line.line_index, &line.raw),
    ));
}

#[cfg(test)]
mod tests {
    use super::super::options::scan_option_lines;
    use super::*;
    use rinx_ast::Domain;

    const PAIRS: &[ConflictingPair] = &[
        ConflictingPair {
            kept: "a",
            ignored: "b",
        },
        ConflictingPair {
            kept: "a",
            ignored: "c",
        },
        ConflictingPair {
            kept: "b",
            ignored: "c",
        },
    ];

    /// The names left of the options `lines` write, and what was reported.
    fn drop_from(lines: &[&str]) -> (Vec<String>, Diagnostics) {
        let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
        let (option_lines, _) = scan_option_lines(&lines);
        let options = option_lines.iter().map(|line| ((), line)).collect();
        let mut diagnostics = Diagnostics::default();
        let left = drop_conflicting_options(
            options,
            PAIRS,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        let names = left.iter().map(|((), line)| line.name.clone()).collect();
        (names, diagnostics)
    }

    #[test]
    fn test_drop_conflicting_options_keeps_options_without_their_counterpart() {
        // Given / When
        let (names, diagnostics) = drop_from(&[":c: 1", ":d: 2"]);

        // Then
        assert_eq!(names, ["c", "d"]);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_drop_conflicting_options_reports_the_ignored_option_on_its_line() {
        // Given the ignored option written first, so the order does not decide
        let (names, diagnostics) = drop_from(&[":b: 1", ":a: 2"]);

        // Then
        assert_eq!(names, ["a"]);
        assert_eq!(diagnostics.iter().count(), 1);
        assert_eq!(
            diagnostics[0].code,
            DiagnosticCode::IncludeConflictingOptions
        );
        assert_eq!(
            diagnostics[0].message,
            "sample: cannot use both :a: and :b:, so :b: is ignored"
        );
        assert_eq!(diagnostics[0].span.map(|span| span.start.line), Some(1));
    }

    #[test]
    fn test_drop_conflicting_options_reports_an_option_once_for_its_first_pair() {
        // Given `:c:`, which both others rule out
        let (names, diagnostics) = drop_from(&[":a: 1", ":b: 2", ":c: 3"]);

        // Then
        assert_eq!(names, ["a"]);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages.len(), 2);
        assert!(messages[1].contains("both :a: and :c:"), "{messages:?}");
    }
}
