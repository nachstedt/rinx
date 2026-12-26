//! Fenced and indented code.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, CodeBlock, CodeBlockSource, CodeLanguage, Directive, Node,
};
use rinx_markdown::{Block, Fence, Text};

use super::blocks::Lowering;
use crate::context::ParseCtx;

impl Lowering<'_, '_> {
    /// The code between two fences, or a directive written as such.
    pub(super) fn fence(&mut self, block: &Block, fence: &Fence, ctx: &ParseCtx<'_>) -> Node {
        let language = language_name(fence.info.text);
        if is_directive_name(language) {
            return self.directive(block, fence, ctx);
        }
        self.code(block, CodeLanguage::parse(language), &fence.content, ctx)
    }

    /// Indented code. No language can be written for it, and MyST-Parser does
    /// not take that of `highlight_language`, as RST does after a `::`.
    pub(super) fn indented_code(&self, block: &Block, content: &Text, ctx: &ParseCtx<'_>) -> Node {
        self.code(block, CodeLanguage::None, content, ctx)
    }

    /// The code `content`, written as `block`.
    fn code(
        &self,
        block: &Block,
        language: CodeLanguage,
        content: &Text,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::LiteralBlock, extent);
        Node::directive(Directive::CodeBlock(CodeBlock {
            source: CodeBlockSource::CodeBlock,
            language,
            content: content.joined().into_owned(),
            caption: None,
            name: None,
            classes: Vec::new(),
            linenos: false,
            lineno_start: None,
            emphasize_lines: Vec::new(),
            force: false,
            span: self.lines.rest_of_line(block.start(), ctx),
        }))
    }
}

/// What `info`, the text behind an opening fence, names: its first word.
fn language_name(info: &str) -> &str {
    info.split_whitespace().next().unwrap_or_default()
}

/// Whether `name`, the first word behind an opening fence, is that of a
/// directive: `{note}`.
fn is_directive_name(name: &str) -> bool {
    name.starts_with('{') && name.ends_with('}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{markdown, reported};

    /// The language and content of the only node of `text`, a code block.
    fn code(text: &str) -> (CodeLanguage, String) {
        match markdown(text).as_slice() {
            [
                Node::Directive {
                    directive: Directive::CodeBlock(block),
                    ..
                },
            ] => (block.language.clone(), block.content.clone()),
            nodes => panic!("a code block: {nodes:?}"),
        }
    }

    #[test]
    fn test_the_language_is_the_first_word_after_the_fence() {
        // Given
        let named = |name: &str| CodeLanguage::parse(name);

        // When / Then
        assert_eq!(code("```python\na\n```\n").0, named("python"));
        assert_eq!(code("~~~  C++ title=\"x\"\na\n~~~\n").0, named("c++"));
        assert_eq!(code("```\na\n```\n").0, CodeLanguage::Inherit);
        assert_eq!(code("    a\n").0, CodeLanguage::None);
        assert_eq!(language_name(" \u{a0}"), "");
    }

    #[test]
    fn test_the_content_is_kept_as_written() {
        // Given
        let text = "> ```\n> \n> a\tb \n>   c\n>\n> ```\n";

        // When
        let nodes = markdown(text);

        // Then
        let Node::BlockQuote { content, .. } = &nodes[0] else {
            panic!("a quote: {nodes:?}");
        };
        let Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } = &content[0]
        else {
            panic!("a code block: {content:?}");
        };
        assert_eq!(block.content, "\na\tb \n  c\n");
        assert_eq!(code("\ta\n\t\tb\n").1, "a\n\tb");
        assert_eq!(code("```\n```\n").1, "");
    }

    #[test]
    fn test_braces_name_a_directive() {
        // Given / When / Then
        assert_eq!(
            ["{note}", "{}", "{a", "note", ""].map(is_directive_name),
            [true, true, false, false, false]
        );
        assert_eq!(
            reported("```{note} x\n```\n"),
            [("markdown.unsupported", 1, 1)]
        );
    }

    #[test]
    fn test_code_is_reported_at_its_fence() {
        // Given
        let document = crate::parse_document("a.md", "\n  ```nope\n  a\n  ```\n");
        let Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } = &document.nodes[0]
        else {
            panic!("a code block: {document:?}");
        };

        // When
        let span = block.span.expect("a parsed document positions the block");

        // Then
        assert_eq!((span.start.line, span.start.column), (2, 3));
        assert_eq!((span.end.line, span.end.column), (2, 10));
    }
}
