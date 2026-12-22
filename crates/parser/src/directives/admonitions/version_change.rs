//! `.. versionadded::`, `.. versionchanged::` and `.. deprecated::`.

use crate::diagnostics::Diagnostics;
use crate::directives::body::MarkerText;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single, unknown};
use crate::directives::spec::{Arguments, DirectiveSpec, OptionSet};
use crate::headings::Adornment;
use crate::inline::{SourceMap, parse_inline_text_mapped};
use rinx_ast::{Directive, Node, VersionChangeKind};

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const VERSION_CHANGE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["versionadded", "versionchanged", "deprecated"],
    doc: "A note on the version that added, changed or deprecated something.",
    arguments: Arguments {
        required: 1,
        optional: 1,
        final_whitespace: true,
    },
    takes_content: true,
    content_hint: None,
    options: OptionSet::NONE,
    accepts_further: false,
};

/// Interprets a version change: the first word after the `::` is the version,
/// and the rest of the argument Sphinx's optional second one, the explanation.
pub(in crate::directives) fn interpret_version_change(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    let Ok(kind) = input.name.parse::<rinx_ast::VersionChangeKind>() else {
        return unknown(input, state);
    };
    single(parse_version_change(
        kind,
        input,
        state.adornment_order,
        state.diagnostics,
    ))
}

/// Parses a version change: its version, its explanation as a paragraph, and
/// its content.
///
/// Reads no options, as Sphinx declares none: a field-looking line here is
/// part of the explanation.
pub(super) fn parse_version_change(
    kind: VersionChangeKind,
    invocation: &DirectiveInvocation<'_, '_>,
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    // A missing version is the reader's to report.
    let version = match invocation.argument(0) {
        "" => "unknown".to_string(),
        version => version.to_string(),
    };
    let mut body = Vec::from_iter(parse_explanation(invocation));
    body.extend(invocation.content().parse(adornment_order, diagnostics));
    Directive::VersionChange {
        kind,
        version,
        body,
    }
}

/// The version change's second argument — the explanation Sphinx lets follow
/// the version — as the paragraph Sphinx makes of it, or `None` when only the
/// version was written.
///
/// An argument is text, never a block, so a line of it may be indented further
/// than the others, or start like a list item, without ending the paragraph.
fn parse_explanation(invocation: &DirectiveInvocation<'_, '_>) -> Option<Node> {
    let ctx = &invocation.ctx;
    let mut text = String::new();
    let mut map = SourceMap::none();
    let mut first_line = None;
    for index in invocation.argument_lines.clone() {
        let line = MarkerText {
            text: invocation.lines[index].trim_end(),
            column: 0,
        };
        let written = if index == invocation.argument_lines.start {
            line.split_first_word().1
        } else {
            line.trim_start()
        };
        if written.text.is_empty() {
            continue;
        }
        first_line.get_or_insert((index, written.column));
        if !text.is_empty() {
            text.push('\n');
        }
        map.push(text.len(), written.text, index, written.column);
        text.push_str(written.text);
    }
    let (first, column) = first_line?;
    let last = invocation.argument_lines.end - 1;
    let width = invocation.lines[last].trim_end().chars().count();
    let extent = ctx
        .position(first, column)
        .zip(ctx.position(last, width))
        .map(|(start, end)| start.to(end));
    Some(Node::Paragraph {
        content: parse_inline_text_mapped(&text, ctx.default_domain, &map, ctx),
        block: ctx.record_block_lines(extent),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::InlineNode;

    fn only_version_change(input: &str) -> (VersionChangeKind, String, Vec<Node>) {
        let doc = parse_document("test.rst", input);
        let [
            Node::Directive {
                directive:
                    Directive::VersionChange {
                        kind,
                        version,
                        body,
                    },
                ..
            },
        ] = &doc.nodes[..]
        else {
            panic!("Expected one VersionChange, got {:?}", doc.nodes);
        };
        (*kind, version.clone(), body.clone())
    }

    #[test]
    fn test_parse_versionchanged_creates_directive() {
        // Given
        let input = ".. versionchanged:: 2.3\n\n   Added async support.";

        // When
        let (kind, version, body) = only_version_change(input);

        // Then
        assert_eq!(kind, VersionChangeKind::Changed);
        assert_eq!(version, "2.3");
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_versionadded_creates_directive() {
        // Given
        let input = ".. versionadded:: 1.0\n\n   Initial release.";

        // When
        let (kind, version, body) = only_version_change(input);

        // Then
        assert_eq!(kind, VersionChangeKind::Added);
        assert_eq!(version, "1.0");
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_deprecated_creates_directive() {
        // Given
        let input = ".. deprecated:: 3.0\n\n   Use new API.";

        // When
        let (kind, version, body) = only_version_change(input);

        // Then
        assert_eq!(kind, VersionChangeKind::Deprecated);
        assert_eq!(version, "3.0");
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_version_change_emits_diagnostic_for_missing_version() {
        // Given
        let input = ".. versionchanged::\n\n   Missing version.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.diagnostics.len(), 1);
        assert_eq!(
            doc.diagnostics[0].message,
            "versionchanged: 1 argument(s) required, 0 supplied"
        );
        assert_eq!(doc.diagnostics[0].span.expect("positioned").start.line, 1);
        let (_, version, body) = only_version_change(input);
        assert_eq!(version, "unknown");
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_version_change_keeps_text_after_the_version() {
        // Given
        let input = ".. versionchanged:: 3.1 Some text\n";

        // When
        let (_, version, body) = only_version_change(input);

        // Then
        assert_eq!(version, "3.1");
        assert_eq!(
            body,
            [Node::paragraph(vec![InlineNode::Text(
                "Some text".to_string()
            )])]
        );
    }

    #[test]
    fn test_parse_version_change_joins_text_after_the_version_with_its_continuation() {
        // Given
        let input = ".. versionchanged:: 3.1 Some text\n   continued.\n\n   Body.\n";

        // When
        let (_, version, body) = only_version_change(input);

        // Then
        assert_eq!(version, "3.1");
        assert_eq!(
            body,
            [
                Node::paragraph(vec![InlineNode::Text("Some text\ncontinued.".to_string())]),
                Node::paragraph(vec![InlineNode::Text("Body.".to_string())]),
            ]
        );
    }

    #[test]
    fn test_parse_version_change_reads_a_field_line_as_content() {
        // Given
        let input = ".. versionadded:: 2.0\n   :class: wide\n";

        // When
        let (_, _, body) = only_version_change(input);

        // Then
        assert_eq!(body.len(), 1);
    }
    #[test]
    fn test_parse_version_change_keeps_an_indented_explanation_line_in_the_paragraph() {
        // Given — an argument's lines, with the version on the marker line or
        // below it, and lines that would start or end a block anywhere else
        for (input, text) in [
            (
                ".. versionchanged:: 3.4\n   One.\n   Two\n     lines.\n",
                "One.\nTwo\nlines.",
            ),
            (
                ".. versionchanged:: 3.4 One\n   two\n     lines.\n",
                "One\ntwo\nlines.",
            ),
            (
                ".. versionchanged::\n   3.4 One\n     line.\n",
                "One\nline.",
            ),
            (
                ".. versionchanged:: 3.4\n   One\n     line.\n",
                "One\nline.",
            ),
            (".. versionchanged:: 3.4\n   - One.\n", "- One."),
        ] {
            // When
            let doc = parse_document("test.rst", input);
            let (_, version, body) = only_version_change(input);

            // Then
            assert_eq!(version, "3.4", "for {input:?}");
            assert_eq!(
                body,
                [Node::paragraph(vec![InlineNode::Text(text.to_string())])],
                "for {input:?}"
            );
            assert_eq!(doc.diagnostics, [], "for {input:?}");
        }
    }

    #[test]
    fn test_parse_version_change_places_its_explanation_where_it_was_written() {
        // Given
        for (input, start, end) in [
            (
                ".. versionadded:: 3.1 Some\n   text\n\n   Body.",
                (1, 23),
                (2, 8),
            ),
            (".. versionadded:: 3.1\n   Some text", (2, 4), (2, 13)),
        ] {
            // When
            let (doc, map) = crate::parse_placed("test.rst", input);

            // Then
            let Node::Directive {
                directive: Directive::VersionChange { body, .. },
                ..
            } = &doc.nodes[0]
            else {
                panic!("expected a version change, found {:?}", doc.nodes);
            };
            let span = body[0]
                .block()
                .and_then(|id| map.block_lines(id))
                .expect("the paragraph records its lines");
            assert_eq!((span.start.line, span.start.column), start, "for {input:?}");
            assert_eq!((span.end.line, span.end.column), end, "for {input:?}");
        }
    }
}
