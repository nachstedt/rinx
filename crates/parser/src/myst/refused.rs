//! What this build recognizes but does not implement: shown as written, in an
//! error block, and reported.

use rinx_ast::{BlockKind as SyntaxBlockKind, Diagnostic, DiagnosticCode, Directive, Node};
use rinx_markdown::{Block, Fence, FrontMatter, Slice, Text};

use super::blocks::Lowering;
use crate::blocks::{UNSUPPORTED_FOOTNOTE, unsupported_in_markdown};
use crate::context::ParseCtx;

impl Lowering<'_, '_> {
    /// A directive, written as `fence`.
    pub(super) fn directive(&mut self, block: &Block, fence: &Fence, ctx: &ParseCtx<'_>) -> Node {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::Directive, extent);
        let source = delimited(
            [fence.marker, fence.info],
            &fence.content,
            fence.closing.as_ref(),
        );
        self.unsupported(block, source, "directives are", ctx)
    }

    /// The document's metadata.
    pub(super) fn front_matter(
        &mut self,
        block: &Block,
        front_matter: &FrontMatter,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let source = delimited(
            [front_matter.opening, front_matter.after_opening],
            &front_matter.content,
            front_matter.closing.as_ref(),
        );
        self.unsupported(block, source, "front matter is", ctx)
    }

    /// `(label)=`.
    pub(super) fn target(&mut self, block: &Block, label: Slice, ctx: &ParseCtx<'_>) -> Node {
        let source = format!("({})=", label.text);
        self.unsupported(block, source, "targets are", ctx)
    }

    /// The text of a footnote.
    pub(super) fn footnote(&mut self, block: &Block, ctx: &ParseCtx<'_>) -> Node {
        let source = self.lines.block_text(block.lines.clone(), block.column);
        let message = UNSUPPORTED_FOOTNOTE.to_string();
        self.refused(
            block,
            source,
            DiagnosticCode::FootnoteUnsupported,
            message,
            ctx,
        )
    }

    /// `block`, whose text is `source`: Markdown a later step implements.
    fn unsupported(
        &mut self,
        block: &Block,
        source: String,
        subject: &str,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let message = unsupported_in_markdown(subject);
        self.refused(
            block,
            source,
            DiagnosticCode::MarkdownUnsupported,
            message,
            ctx,
        )
    }

    /// `block`, whose text is `source`, shown as written and reported at its
    /// first line.
    fn refused(
        &mut self,
        block: &Block,
        source: String,
        code: DiagnosticCode,
        message: String,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let first_line = self.lines.rest_of_line(block.start(), ctx);
        self.diagnostics
            .push(Diagnostic::at(code, message.clone(), first_line));
        Node::directive(Directive::RefusedSource { source, message })
    }
}

/// A block between two delimiters as it was written, without the indentation
/// or the quote it stands in.
fn delimited(opening: [Slice; 2], content: &Text, closing: Option<&Slice>) -> String {
    let mut source = opening.map(|slice| slice.text).concat();
    source.truncate(source.trim_end().len());
    if !content.lines().is_empty() {
        source.push('\n');
        source.push_str(&content.joined());
    }
    if let Some(closing) = closing {
        source.push('\n');
        source.push_str(closing.text);
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{markdown, reported};

    /// What the only node of `text`, an error block, quotes.
    fn quoted(text: &str) -> String {
        match markdown(text).as_slice() {
            [
                Node::Directive {
                    directive: Directive::RefusedSource { source, .. },
                    ..
                },
            ] => source.clone(),
            nodes => panic!("an error block: {nodes:?}"),
        }
    }

    #[test]
    fn test_what_is_not_implemented_is_quoted_and_reported() {
        // Given — as a text and as it is quoted
        let unsupported = [
            ("```{note} A\n:class: b\n\n*c*\n```\n", None),
            ("~~~~{note}\n~~~\n", None),
            (
                "  ```{note}  \n    a\n  ```  \n",
                Some("```{note}\n  a\n```"),
            ),
            ("---\ntitle: a\n---\n", None),
            ("--- x\na\n...\n", None),
            ("(a b)=\n", None),
        ];

        for (text, expected) in unsupported {
            // When
            let source = quoted(text);

            // Then
            assert_eq!(source, expected.unwrap_or(text.trim_end()), "{text}");
            let reported = reported(text);
            assert_eq!(reported.len(), 1, "{text}");
            assert_eq!(reported[0].0, "markdown.unsupported", "{text}");
        }
    }

    #[test]
    fn test_a_footnote_has_a_code_of_its_own() {
        // Given
        let text = "[^a]: one\n    two\n\n    - three\n\nx\n";

        // When
        let nodes = markdown(text);

        // Then
        assert_eq!(nodes.len(), 2);
        assert_eq!(reported(text), [("footnote.unsupported", 1, 1)]);
        assert_eq!(quoted("[^a]: one\n    two\n"), "[^a]: one\n    two");
    }

    #[test]
    fn test_front_matter_is_only_read_at_the_start() {
        // Given / When / Then
        assert_eq!(
            reported("> ---\n> a: b\n> ---\n"),
            [],
            "a line and a heading"
        );
        assert_eq!(
            reported("a\n\n---\nb: c\n---\n"),
            [("heading.level-skipped", 4, 1)]
        );
    }
}
