//! Where a transition may stand, in reStructuredText and in Markdown, whose
//! name for it is a thematic break.

use rinx_ast::{Diagnostic, DiagnosticCode, Node, Span};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::document_head::DocumentHead;

/// Reports the transition written at `line` where docutils allows none,
/// `before` being the node above it, and `is_last` whether nothing is below.
pub(crate) fn report_misplaced_transition(
    before: Option<&Node>,
    is_last: bool,
    line: Option<Span>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    // docutils makes an element of the document's leading fields, which are no
    // node here. The transition is below that then.
    let is_below_fields =
        before.is_none() && ctx.document_head().is_some_and(DocumentHead::has_fields);
    let misplaced = misplaced_after(before)
        .filter(|_| !is_below_fields)
        .into_iter()
        .chain(is_last.then_some(MISPLACED_LAST));
    diagnostics.extend(misplaced.map(|(code, message)| Diagnostic::at(code, message, line)));
}

/// Why docutils refuses a transition after `before`, the node above it if there
/// is one. It is shown all the same.
///
/// A heading starts a section, whose first element is no more allowed to be a
/// transition than the document's.
const fn misplaced_after(before: Option<&Node>) -> Option<(DiagnosticCode, &'static str)> {
    match before {
        None | Some(Node::Heading { .. }) => Some((
            DiagnosticCode::TransitionAtDocumentStart,
            "transition (horizontal rule) may not begin the document or a section",
        )),
        Some(Node::Transition { .. }) => Some((
            DiagnosticCode::TransitionAdjacent,
            "transition (horizontal rule) may not immediately follow another transition",
        )),
        _ => None,
    }
}

/// Why docutils refuses a transition with nothing below it.
const MISPLACED_LAST: (DiagnosticCode, &str) = (
    DiagnosticCode::TransitionAtDocumentEnd,
    "transition (horizontal rule) may not end the document",
);

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::parse_document;

    /// The codes reported for the text `input` of a document named `path`.
    fn codes_of(path: &str, input: &str) -> Vec<DiagnosticCode> {
        let document = parse_document(path, input);
        document.diagnostics.iter().map(|d| d.code).collect()
    }

    #[test]
    fn test_report_misplaced_transition_knows_the_fields_above() {
        // Given
        let head = DocumentHead::default();
        let base = ParseCtx::default();
        let ctx = base.with_document_head(Some(&head));
        let codes = |is_last| {
            let mut diagnostics = Diagnostics::default();
            report_misplaced_transition(None, is_last, None, &mut diagnostics, &ctx);
            diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
        };

        // When
        let without_fields = codes(true);
        head.end_with_fields(BTreeMap::from([("orphan".to_string(), String::new())]));
        let below_fields = [codes(false), codes(true)];

        // Then
        assert_eq!(
            without_fields,
            [
                DiagnosticCode::TransitionAtDocumentStart,
                DiagnosticCode::TransitionAtDocumentEnd
            ]
        );
        assert_eq!(
            below_fields,
            [vec![], vec![DiagnosticCode::TransitionAtDocumentEnd]]
        );
    }

    #[test]
    fn test_parse_reports_a_transition_directly_below_a_title() {
        // Given — a title, one of a later section, one below the metadata, and
        // one without a blank line below
        let inputs = [
            ("a.rst", "Title\n=====\n\n-----\n\nText\n"),
            ("a.rst", "A\n=\n\nText\n\nB\n-\n\n-----\n\nText\n"),
            ("a.rst", ":orphan:\n\nTitle\n=====\n\n-----\n\nText\n"),
            ("a.rst", "Title\n=====\n-----\n\nText\n"),
            ("a.md", "# Title\n\n---\n\nText\n"),
        ];

        for (path, input) in inputs {
            // When
            let codes = codes_of(path, input);

            // Then
            assert_eq!(
                codes,
                [DiagnosticCode::TransitionAtDocumentStart],
                "{input}"
            );
        }
    }

    #[test]
    fn test_parse_accepts_a_transition_with_an_element_above() {
        // Given — a comment, a target and fields are elements for docutils too
        let inputs = [
            ("a.rst", "Title\n=====\n\n.. c\n\n-----\n\nText\n"),
            ("a.rst", "Title\n=====\n\n.. _a:\n\n-----\n\nText\n"),
            ("a.rst", "Title\n=====\n\n:a: b\n\n-----\n\nText\n"),
            ("a.rst", "A\n=\n\nText\n\n-----\n\nB\n-\n\nText\n"),
            ("a.rst", ":orphan:\n\n-----\n\nText\n"),
            ("a.md", "---\norphan: true\n---\n\n---\n\nText\n"),
        ];

        for (path, input) in inputs {
            // When
            let codes = codes_of(path, input);

            // Then
            assert!(codes.is_empty(), "{input}: {codes:?}");
        }
    }

    #[test]
    fn test_misplaced_after_a_heading_or_another() {
        // Given
        let heading = Node::Heading {
            slug: None,
            level: 1,
            name: None,
            text: Vec::new(),
            block: None,
            classes: Vec::new(),
        };
        let above = [
            None,
            Some(heading),
            Some(Node::Transition { block: None }),
            Some(Node::Comment),
        ];

        // When
        let codes = above.map(|node| misplaced_after(node.as_ref()).map(|(code, _)| code));

        // Then
        assert_eq!(
            codes,
            [
                Some(DiagnosticCode::TransitionAtDocumentStart),
                Some(DiagnosticCode::TransitionAtDocumentStart),
                Some(DiagnosticCode::TransitionAdjacent),
                None
            ]
        );
    }
}
