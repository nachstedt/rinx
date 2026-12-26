//! How deeply a document's markup may nest.

use rinx_ast::{
    Diagnostic, DiagnosticCode, InlineNode, MAX_INLINE_NESTING, Node, Span,
    for_each_inline_list_mut, limit_inline_nesting,
};

use crate::diagnostics::Diagnostics;

/// How many blocks may be written inside each other: lists, block quotes,
/// table cells, directives' bodies, each `.. include::` around them counting
/// as one. A chain of `replace` substitutions has the same limit, which the
/// markup around its references counts towards.
///
/// Every phase walks the tree recursively, so without a limit a document
/// nested deeply enough overflows the stack, which aborts the process. The
/// one place that enforces it is [`crate::blocks::parse_blocks`], through
/// which each nested block is read; a tree it returns is safe to serialize,
/// read back, analyze, render and drop.
///
/// Several times what real documents nest (`CPython`'s reach 5), and few
/// enough that a debug build needs at most half of the 2 MiB stack a language
/// server's worker thread has, whichever construct nests —
/// `crates/worker/tests/integration/nesting_depth.rs` takes each through every
/// phase. docutils runs into Python's recursion limit at 100 to 160 levels.
pub(crate) const MAX_NESTING: usize = 32;

/// Holds every inline text of `nodes`, a whole document's, to
/// [`MAX_INLINE_NESTING`], reporting each that nests deeper once.
///
/// Runs before substitutions are resolved, which recurses into inline content
/// relying on it, as every phase after the parser does. What a definition adds
/// is held to the limit where it is used.
pub(crate) fn limit_inline_texts(nodes: &mut [Node], diagnostics: &mut Diagnostics) {
    for_each_inline_list_mut(nodes, &mut |inlines| {
        limit_inlines(inlines, None, diagnostics);
    });
}

/// Takes away the markup nested too deeply in `inlines`, one text, keeping
/// what it holds. Reports it where it was written, or at `text_span` where
/// it has no position.
///
/// reStructuredText nests no inline markup, and Markdown is held to the limit
/// as it is read, so only what a substitution nests is ever cut.
pub(crate) fn limit_inlines(
    inlines: &mut Vec<InlineNode>,
    text_span: Option<Span>,
    diagnostics: &mut Diagnostics,
) {
    if let Some(too_deep) = limit_inline_nesting(inlines, 0) {
        report_inline_too_deep(too_deep.span.or(text_span), diagnostics);
    }
}

/// Reports markup taken away at `span` for nesting deeper than
/// [`MAX_INLINE_NESTING`].
pub(crate) fn report_inline_too_deep(span: Option<Span>, diagnostics: &mut Diagnostics) {
    diagnostics.push(inline_too_deep(span));
}

/// The diagnostic of markup at `span` taken away for nesting deeper than
/// [`MAX_INLINE_NESTING`].
pub(crate) fn inline_too_deep(span: Option<Span>) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::InlineDepthExceeded,
        format!(
            "emphasis and links nested more than {MAX_INLINE_NESTING} deep; \
             the markup below that has no effect"
        ),
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Position, inline_plain_text};

    /// Text in more emphases than are followed.
    fn too_deep() -> Vec<InlineNode> {
        (0..=MAX_INLINE_NESTING).fold(vec![InlineNode::Text("core".to_string())], |content, _| {
            vec![InlineNode::Emphasis(content)]
        })
    }

    fn span() -> Span {
        Span::new(Position::new(2, 1), Position::new(2, 5))
    }

    #[test]
    fn test_limit_inlines_reports_markup_too_deep_at_the_text_holding_it() {
        // Given
        let mut inlines = too_deep();
        let mut diagnostics = Diagnostics::default();

        // When
        limit_inlines(&mut inlines, Some(span()), &mut diagnostics);

        // Then
        let reported = diagnostics.into_parts().0;
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].code, DiagnosticCode::InlineDepthExceeded);
        assert_eq!(reported[0].span, Some(span()));
        assert_eq!(inline_plain_text(&inlines), "core");
        assert!(limit_inline_nesting(&mut inlines, 0).is_none());
    }

    #[test]
    fn test_limit_inlines_says_nothing_about_ordinary_markup() {
        // Given
        let mut inlines = vec![InlineNode::Strong(vec![InlineNode::Text("a".to_string())])];
        let written = inlines.clone();
        let mut diagnostics = Diagnostics::default();

        // When
        limit_inlines(&mut inlines, None, &mut diagnostics);

        // Then
        assert!(diagnostics.into_parts().0.is_empty());
        assert_eq!(inlines, written);
    }

    #[test]
    fn test_limit_inline_texts_reports_once_for_each_text() {
        // Given
        let mut nodes = vec![
            Node::paragraph(too_deep()),
            Node::BlockQuote {
                content: vec![Node::paragraph([too_deep(), too_deep()].concat())],
                attribution: None,
                block: None,
                classes: Vec::new(),
            },
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        limit_inline_texts(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(diagnostics.into_parts().0.len(), 2);
    }
}
