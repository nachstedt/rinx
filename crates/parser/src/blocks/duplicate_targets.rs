//! Reporting an explicit target name a document defines more than once.
//!
//! docutils' "Duplicate explicit target name": a `.. _label:`, a `:name:`,
//! an external target and an embedded `` `text <destination>`_ `` share one
//! namespace, and a name given two meanings in it stands for neither
//! (`docs/decisions/039-duplicate-definitions.md`). Which names that is
//! `rinx_ast::duplicate_explicit_targets` decides, for every phase alike;
//! this pass only says so where each later definition was written. It runs
//! on the finished document, so a target spliced in by `.. include::` or
//! `rst_prolog` clashes with the document's own as it does in docutils.

use rinx_ast::{
    Diagnostic, DiagnosticCode, ExplicitTarget, Node, SourceMap, Span, duplicate_explicit_targets,
    explicit_targets, where_defined,
};

/// One `target.duplicate-name` warning on every definition of a name
/// `nodes` define twice but the first in source order, at its name, saying
/// where the first stands. `source_files` names the `.. include::`d files a
/// span may point into, by its file id.
pub(super) fn report_duplicate_targets(
    nodes: &[Node],
    source_map: &SourceMap,
    source_files: &[String],
) -> Vec<Diagnostic> {
    let targets = explicit_targets(nodes);
    let mut diagnostics = Vec::new();
    for (name, definitions) in duplicate_explicit_targets(&targets) {
        let mut placed: Vec<(Option<Span>, &ExplicitTarget<'_>)> = definitions
            .into_iter()
            .map(|target| (target.definition_span(Some(source_map)), target))
            .collect();
        // Unplaced definitions — generated content — sort last.
        placed.sort_by_key(|(span, _)| span.map_or((1, None), |span| (0, Some(span.start))));
        let Some(((first, _), later)) = placed.split_first() else {
            continue;
        };
        for (span, target) in later {
            let at = target.name_span(Some(source_map)).or(*span);
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::TargetDuplicateName,
                format!(
                    "Target '{}' is already defined{}, so it links to neither; rename one of them.",
                    name.as_str(),
                    where_defined(*first, at, source_files),
                ),
                at,
            ));
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParseCtx;

    /// The `(line, message)` of every `target.duplicate-name` `input`'s
    /// parse reports.
    fn duplicates_in(input: &str) -> Vec<(u32, String)> {
        let parsed = crate::parse("page.rst", input, &ParseCtx::default());
        parsed
            .document
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagnosticCode::TargetDuplicateName)
            .map(|diagnostic| {
                (
                    diagnostic.span.map_or(0, |span| span.start.line),
                    diagnostic.message.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn test_reports_a_label_written_twice_at_the_second() {
        // When
        let reported = duplicates_in(".. _intro:\n\nFirst.\n\n.. _Intro:\n\nSecond.\n");

        // Then
        assert_eq!(
            reported,
            [(
                5,
                "Target 'intro' is already defined on line 1, so it links to neither; rename one of them."
                    .to_string()
            )]
        );
    }

    #[test]
    fn test_reports_a_chained_name_given_a_destination_too() {
        // When — `a` leads to the very URL below, as docutils also refuses
        let reported = duplicates_in(
            ".. _a:\n.. _b: https://one.example\n\nText.\n\n.. _a: https://one.example\n",
        );

        // Then
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].0, 6);
    }

    #[test]
    fn test_reports_a_label_clashing_with_a_name() {
        // When
        let reported = duplicates_in(
            ".. _results:\n\nText.\n\n.. code-block:: python\n   :name: results\n\n   x = 1\n",
        );

        // Then
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].0, 6);
    }

    #[test]
    fn test_reports_an_external_target_given_two_urls() {
        // When
        let reported =
            duplicates_in(".. _ext: https://a.example\n.. _ext: https://b.example\n\nSee ext_.\n");

        // Then
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].0, 2);
    }

    #[test]
    fn test_accepts_one_url_repeated_and_an_embedded_reference_written_twice() {
        // When / Then
        assert!(
            duplicates_in(
                ".. _same: https://c.example\n.. _same: https://c.example\n\n`Python <https://python.org>`_ and `Python <https://python.org>`_.\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn test_reports_every_later_definition_of_a_name_written_thrice() {
        // When
        let reported = duplicates_in(".. _a:\n\nOne.\n\n.. _a:\n\nTwo.\n\n.. _a:\n\nThree.\n");

        // Then
        let lines: Vec<u32> = reported.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [5, 9]);
    }

    #[test]
    fn test_reports_nothing_for_distinct_names() {
        // When / Then
        assert!(duplicates_in(".. _a:\n\nOne.\n\n.. _b:\n\nTwo.\n").is_empty());
    }
}
