use crate::diagnostics::Diagnostics;
use rinx_ast::{Diagnostic, DiagnosticCode, Node};

use crate::context::ParseCtx;

/// Tries to parse an RST transition (horizontal rule) starting at line `i`.
///
/// A transition is a single line of 4 or more repeated identical ASCII punctuation
/// characters (e.g. `----` or `====`), with a blank line (or document boundary)
/// immediately after it.
///
/// The line before it is not looked at, as in docutils: this is only asked at
/// the start of a block, and a block may start straight after one that ended
/// without a blank line, such as the `=======` left behind when `- Title` over
/// `=======` reads as a one-item bullet list.
///
/// The RST spec also says a transition should not begin or end the document, nor
/// immediately follow another transition; violations are reported as diagnostics
/// rather than rejected, since rinx's parser is error-resilient.
pub(super) fn try_parse_transition(
    lines: &[&str],
    i: usize,
    nodes: &[Node],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let line = lines[i].trim();
    let mut chars = line.chars();
    let first = chars.next()?;
    if line.len() < 4 || !first.is_ascii_punctuation() || !chars.all(|c| c == first) {
        return None;
    }

    let followed_by_blank = i + 1 >= lines.len() || lines[i + 1].trim().is_empty();
    if !followed_by_blank {
        return None;
    }

    let span = ctx.line_span(i, lines[i]);
    if nodes.is_empty() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TransitionAtDocumentStart,
            "transition (horizontal rule) may not begin the document",
            span,
        ));
    } else if matches!(nodes.last(), Some(Node::Transition { .. })) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TransitionAdjacent,
            "transition (horizontal rule) may not immediately follow another transition",
            span,
        ));
    }
    if lines[i + 1..].iter().all(|l| l.trim().is_empty()) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TransitionAtDocumentEnd,
            "transition (horizontal rule) may not end the document",
            span,
        ));
    }

    Some((1, Node::Transition { block: None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;

    #[test]
    fn test_try_parse_transition_matches_hyphens() {
        // Given
        let lines = vec!["", "----", ""];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, Some((1, Node::Transition { block: None })));
    }

    #[test]
    fn test_try_parse_transition_matches_other_punctuation_characters() {
        // Given
        let lines = vec!["", "====", ""];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, Some((1, Node::Transition { block: None })));
    }

    #[test]
    fn test_try_parse_transition_returns_none_for_fewer_than_four_characters() {
        // Given
        let lines = vec!["", "---", ""];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_transition_returns_none_for_mixed_characters() {
        // Given
        let lines = vec!["", "--==", ""];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_transition_matches_without_preceding_blank_line() {
        // Given — a rule starting a block straight after one that ended
        // without a blank line, such as a list cut short by an unindent:
        // docutils reads it as a transition all the same
        let lines = vec!["- item", "----", "", "Text"];
        let nodes = vec![Node::paragraph(Vec::new())];
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, Some((1, Node::Transition { block: None })));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_try_parse_transition_returns_none_without_following_blank_line() {
        // Given
        let lines = vec!["", "----", "Some text"];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_transition_matches_at_start_of_document() {
        // Given
        let lines = vec!["----", ""];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            0,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, Some((1, Node::Transition { block: None })));
    }

    #[test]
    fn test_try_parse_transition_matches_at_end_of_document() {
        // Given
        let lines = vec!["", "----"];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        let result = try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, Some((1, Node::Transition { block: None })));
    }

    #[test]
    fn test_try_parse_transition_emits_diagnostic_when_beginning_document() {
        // Given — no nodes parsed yet
        let lines = vec!["----", "", "More text"];
        let nodes = Vec::new();
        let mut diagnostics = Diagnostics::default();
        // When
        try_parse_transition(
            &lines,
            0,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("begin the document"))
        );
    }

    #[test]
    fn test_try_parse_transition_emits_diagnostic_when_ending_document() {
        // Given — only blank lines remain afterwards
        let lines = vec!["Some text", "", "----", "", "  "];
        let nodes = vec![Node::paragraph(vec![])];
        let mut diagnostics = Diagnostics::default();
        // When
        try_parse_transition(
            &lines,
            2,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("end the document"))
        );
    }

    #[test]
    fn test_try_parse_transition_emits_diagnostic_when_immediately_adjacent() {
        // Given — the previously parsed node is also a transition
        let lines = vec!["", "----", "", "Some text"];
        let nodes = vec![Node::Transition { block: None }];
        let mut diagnostics = Diagnostics::default();
        // When
        try_parse_transition(
            &lines,
            1,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("immediately follow another transition"))
        );
    }

    #[test]
    fn test_try_parse_transition_no_diagnostic_for_well_formed_transition() {
        // Given — a transition with content both before and after
        let lines = vec!["Some text", "", "----", "", "More text"];
        let nodes = vec![Node::paragraph(vec![])];
        let mut diagnostics = Diagnostics::default();
        // When
        try_parse_transition(
            &lines,
            2,
            &nodes,
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert!(diagnostics.is_empty());
    }
}

#[cfg(test)]
mod integration_tests {
    use crate::parse_document;
    use rinx_ast::{InlineNode, Node, Position, Span};

    // --- Transition integration tests ---

    #[test]
    fn test_parse_transition_between_paragraphs_produces_no_diagnostics() {
        // Given
        let input = "First paragraph.\n\n----\n\nSecond paragraph.";
        // When
        let doc = parse_document("test.rst", input);
        // Then
        assert_eq!(
            doc.nodes,
            vec![
                Node::paragraph(vec![InlineNode::Text("First paragraph.".to_string())]),
                Node::Transition { block: None },
                Node::paragraph(vec![InlineNode::Text("Second paragraph.".to_string())]),
            ]
        );
        assert!(doc.diagnostics.is_empty());
    }

    #[test]
    fn test_parse_real_heading_is_unaffected_by_transition_dispatch() {
        // Given — a normal underline-only heading, adjacent to the transition dispatch
        let input = "Heading\n=======\n\nSome text.";
        // When
        let (doc, map) = crate::parse_placed("test.rst", input);
        // Then
        assert_eq!(doc.nodes.len(), 2);
        assert_eq!(
            crate::placed_heading(&doc.nodes[0], &map),
            (
                1,
                vec![InlineNode::Text("Heading".to_string())],
                Some(Span::new(Position::new(1, 1), Position::new(1, 8)))
            )
        );
        assert_eq!(
            crate::unplaced_node(&doc.nodes[1]),
            Node::paragraph(vec![InlineNode::Text("Some text.".to_string())])
        );
    }

    #[test]
    fn test_parse_transition_at_document_start_emits_diagnostic() {
        // Given
        let input = "----\n\nSome text.";
        // When
        let doc = parse_document("test.rst", input);
        // Then
        assert_eq!(doc.nodes[0], Node::Transition { block: None });
        assert!(
            doc.diagnostics
                .iter()
                .any(|d| d.message.contains("begin the document"))
        );
    }
}
