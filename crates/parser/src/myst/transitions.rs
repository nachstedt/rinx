//! Where a thematic break may stand.

use rinx_ast::{DiagnosticCode, Node};

/// Why docutils refuses a transition after `before`, the node above it if there
/// is one. It is shown all the same.
///
/// A heading starts a section, whose first element is no more allowed to be a
/// transition than the document's.
pub(super) const fn misplaced_after(
    before: Option<&Node>,
) -> Option<(DiagnosticCode, &'static str)> {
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
pub(super) const MISPLACED_LAST: (DiagnosticCode, &str) = (
    DiagnosticCode::TransitionAtDocumentEnd,
    "transition (horizontal rule) may not end the document",
);

#[cfg(test)]
mod tests {
    use super::*;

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
