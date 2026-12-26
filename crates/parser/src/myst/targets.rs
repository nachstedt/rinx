//! Labels: `(name)=`, which names what stands below it.

use rinx_ast::{Named, Node, TargetName, TokenKind, TokenModifier, TokenModifiers};
use rinx_markdown::Slice;

use super::places::span;
use crate::context::ParseCtx;

/// The target called `label`: what `.. _label:` is in reStructuredText.
///
/// The name is as written, for Markdown reads no markup or escape in it.
pub(super) fn target(label: Slice, ctx: &ParseCtx<'_>) -> Node {
    let written = span(label.span(), ctx);
    ctx.record_token(
        TokenKind::Reference,
        TokenModifiers::NONE.with(TokenModifier::Declaration),
        written,
    );
    Node::Target {
        name: Named::new(TargetName::new(label.text), ctx.record_name(written)),
        destination: None,
        block: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{markdown, reported};

    #[test]
    fn test_a_target_is_a_label_placed_at_its_name() {
        // Given
        let source = "> (A  \\*b*)=\n> # Title\n";

        // When
        let (document, map) = crate::parse_placed("a.md", source);

        // Then
        let Node::BlockQuote { content, .. } = &document.nodes[0] else {
            panic!("a quote: {:?}", document.nodes);
        };
        let Node::Target {
            name, destination, ..
        } = &content[0]
        else {
            panic!("a target: {content:?}");
        };
        assert_eq!(name.value(), &TargetName::new("a \\*b*"));
        assert_eq!(*destination, None);
        let span = map.name_span(name.id().expect("a placed name"));
        let span = span.expect("its characters");
        assert_eq!(
            (span.start.line, span.start.column, span.end.column),
            (1, 4, 11)
        );
        assert!(document.diagnostics.is_empty());
    }

    #[test]
    fn test_a_label_written_twice_is_reported_as_in_restructuredtext() {
        // Given
        let source = "(a)=\nx\n\n(A)=\ny\n";

        // When / Then
        assert_eq!(markdown(source).len(), 4);
        let found = reported(source);
        assert!(
            found
                .iter()
                .all(|(code, ..)| *code == "target.duplicate-name"),
            "{found:?}"
        );
        assert!(!found.is_empty());
    }
}
