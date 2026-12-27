//! Where a transition may stand, in reStructuredText and in Markdown, whose
//! name for it is a thematic break.

use rinx_ast::{Diagnostic, DiagnosticCode, Directive, DomainObjectBody, Node, SourceMap, Span};

use crate::diagnostics::Diagnostics;
use crate::document_head::DocumentHead;

/// Reports each transition of a finished document where docutils allows none.
///
/// `nodes` are the document's, `head` is what was read at its start, and
/// `source_map` says where the nodes were written. Only the whole document
/// knows what stands around a transition that an included file, the prolog or a
/// substitution starts or ends with, so docutils' `Transitions` looks at that
/// too.
///
/// A list, a quote or another container may hold no transition at all. One in
/// reStructuredText is reported where it is read: see
/// [`report_transition_in_container`].
pub(crate) fn report_misplaced_transitions(
    nodes: &[Node],
    head: &DocumentHead,
    source_map: &SourceMap,
    diagnostics: &mut Diagnostics,
) {
    let start = diagnostics.count();
    report_among(nodes, head.has_fields(), source_map, diagnostics);
    // All that a substitution stands for is at one place.
    diagnostics.drop_repeated_from(start);
}

/// Reports the misplaced transitions of `nodes`, which are the document's or
/// the content of a domain object. `is_below_fields` says whether the
/// document's leading fields are above, an element for docutils but no node.
fn report_among(
    nodes: &[Node],
    is_below_fields: bool,
    source_map: &SourceMap,
    diagnostics: &mut Diagnostics,
) {
    let mut elements = Vec::with_capacity(nodes.len());
    collect_elements(nodes, &mut elements);
    let last = elements
        .iter()
        .rposition(|node| !matches!(node, Node::SectionEnd { .. }));
    let mut above = None;
    for (index, &node) in elements.iter().enumerate() {
        match node {
            Node::Transition { block } => {
                let line = block.and_then(|id| source_map.block_lines(id));
                let is_first_below_fields = is_below_fields && index == 0;
                let misplaced = misplaced_after(above).filter(|_| !is_first_below_fields);
                report(misplaced, last == Some(index), line, diagnostics);
            }
            // docutils moves a transition that ends a section below it.
            Node::SectionEnd { .. } if matches!(above, Some(Node::Transition { .. })) => continue,
            Node::Directive {
                directive: Directive::DomainObject { object },
                ..
            } if !matches!(object, DomainObjectBody::PyModule { .. }) => {
                report_among(object.body(), false, source_map, diagnostics);
            }
            _ => {}
        }
        above = Some(node);
    }
}

/// Adds `nodes` to `elements`, with the content of a `py:module` below it: Sphinx
/// makes that a part of what is around the directive.
fn collect_elements<'n>(nodes: &'n [Node], elements: &mut Vec<&'n Node>) {
    for node in nodes {
        elements.push(node);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::PyModule { body, .. },
                },
            ..
        } = node
        {
            collect_elements(body, elements);
        }
    }
}

/// Reports the transition written at `line` in a container if it starts or ends
/// it or follows another, `before` being the node above it, and `is_last`
/// whether nothing is below.
pub(crate) fn report_transition_in_container(
    before: Option<&Node>,
    is_last: bool,
    line: Option<Span>,
    diagnostics: &mut Diagnostics,
) {
    report(misplaced_after(before), is_last, line, diagnostics);
}

/// Reports the transition at `line` for `misplaced`, and for being the last
/// element if it `is_last`.
fn report(
    misplaced: Option<(DiagnosticCode, &'static str)>,
    is_last: bool,
    line: Option<Span>,
    diagnostics: &mut Diagnostics,
) {
    let found = misplaced
        .into_iter()
        .chain(is_last.then_some(MISPLACED_LAST));
    diagnostics.extend(found.map(|(code, message)| Diagnostic::at(code, message, line)));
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
    use super::*;
    use crate::parse_document;

    /// The codes reported for the text `input` of a document named `path`.
    fn codes_of(path: &str, input: &str) -> Vec<DiagnosticCode> {
        let document = parse_document(path, input);
        document.diagnostics.iter().map(|d| d.code).collect()
    }

    /// The codes [`report_misplaced_transitions`] gives for `nodes`, below
    /// `fields`.
    fn codes_among(nodes: &[Node], fields: &[&str]) -> Vec<DiagnosticCode> {
        let head = DocumentHead::default();
        let fields = fields.iter().map(|name| (name.to_string(), String::new()));
        head.end_with_fields(fields.collect());
        let mut diagnostics = Diagnostics::default();
        report_misplaced_transitions(nodes, &head, &SourceMap::default(), &mut diagnostics);
        diagnostics.iter().map(|d| d.code).collect()
    }

    fn section_end() -> Node {
        Node::SectionEnd {
            level: 0,
            block: None,
        }
    }

    #[test]
    fn test_report_misplaced_transitions_knows_the_fields_above() {
        // Given
        let only = [Node::Transition { block: None }];

        // When
        let without_fields = codes_among(&only, &[]);
        let below_fields = codes_among(&only, &["orphan"]);

        // Then
        assert_eq!(
            without_fields,
            [
                DiagnosticCode::TransitionAtDocumentStart,
                DiagnosticCode::TransitionAtDocumentEnd
            ]
        );
        assert_eq!(below_fields, [DiagnosticCode::TransitionAtDocumentEnd]);
    }

    #[test]
    fn test_report_misplaced_transitions_looks_past_the_end_of_a_section() {
        // Given
        let line = || Node::Transition { block: None };
        let at_end = [Node::Comment, line(), section_end()];
        let twice = [Node::Comment, line(), section_end(), line(), Node::Comment];
        let below_section = [Node::Comment, section_end(), line(), Node::Comment];

        // When / Then
        assert_eq!(
            codes_among(&at_end, &[]),
            [DiagnosticCode::TransitionAtDocumentEnd]
        );
        assert_eq!(
            codes_among(&twice, &[]),
            [DiagnosticCode::TransitionAdjacent]
        );
        assert_eq!(codes_among(&below_section, &[]), []);
    }

    #[test]
    fn test_report_misplaced_transitions_reports_one_place_once() {
        // Given — as a substitution gives, all of it at one place
        let nodes = [
            Node::Comment,
            Node::Transition { block: None },
            Node::Transition { block: None },
            Node::Transition { block: None },
            Node::Comment,
        ];

        // When / Then
        assert_eq!(
            codes_among(&nodes, &[]),
            [DiagnosticCode::TransitionAdjacent]
        );
    }

    #[test]
    fn test_parse_takes_the_content_of_a_module_for_the_documents() {
        // Given
        let module = "a\n\n.. py:module:: m\n\n   ----\n\n   b\n\n   ----\n";

        // When / Then
        assert_eq!(codes_of("a.rst", &format!("{module}\nc\n")), []);
        assert_eq!(
            codes_of("a.rst", module),
            [DiagnosticCode::TransitionAtDocumentEnd]
        );
    }

    #[test]
    fn test_parse_reports_a_transition_at_the_edge_of_a_container_once() {
        // Given — a container, and one whose content may have titles
        for directive in ["note::", "py:function:: f()"] {
            let input = format!("a\n\n.. {directive}\n\n   ----\n\n   b\n\n   ----\n\nc\n");

            // When
            let codes = codes_of("a.rst", &input);

            // Then
            assert_eq!(
                codes,
                [
                    DiagnosticCode::TransitionAtDocumentStart,
                    DiagnosticCode::TransitionAtDocumentEnd
                ],
                "{directive}"
            );
        }
    }

    #[test]
    fn test_report_transition_in_container_reports_both_edges() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        report_transition_in_container(None, true, None, &mut diagnostics);
        report_transition_in_container(Some(&Node::Comment), false, None, &mut diagnostics);

        // Then
        let codes: Vec<_> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [
                DiagnosticCode::TransitionAtDocumentStart,
                DiagnosticCode::TransitionAtDocumentEnd
            ]
        );
    }

    #[test]
    fn test_parse_accepts_no_transition_above_what_leaves_no_element() {
        // Given — a default role, and a link definition
        let inputs = [
            ("a.rst", "a\n\n----\n\n.. default-role:: math\n"),
            ("a.md", "a\n\n---\n\n[x]: http://a.b\n"),
        ];

        for (path, input) in inputs {
            // When / Then
            assert_eq!(
                codes_of(path, input),
                [DiagnosticCode::TransitionAtDocumentEnd],
                "{input}"
            );
        }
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
