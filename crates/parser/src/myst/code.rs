//! Fenced and indented code.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, CodeBlock, CodeBlockSource, CodeLanguage, Directive, Node,
};
use rinx_markdown::{Block, Fence, Text};

use super::blocks::Lowering;
use crate::context::ParseCtx;

impl Lowering<'_, '_> {
    /// The code between two fences.
    pub(super) fn fence(&self, block: &Block, fence: &Fence, ctx: &ParseCtx<'_>) -> Node {
        let language = first_word(fence.info.text);
        let numbered = &ctx.myst_config().number_code_blocks;
        // What no name was written for counts by the language it gets.
        let is_numbered = !numbered.is_empty()
            && if language.is_empty() {
                numbered.contains(&self.state.highlighted())
            } else {
                numbered.contains(language)
            };
        let language = CodeLanguage::parse(language);
        self.code(block, language, is_numbered, &fence.content, ctx)
    }

    /// Indented code. No language can be written for it, and MyST-Parser does
    /// not take that of `highlight_language`, as RST does after a `::`.
    pub(super) fn indented_code(&self, block: &Block, content: &Text, ctx: &ParseCtx<'_>) -> Node {
        self.code(block, CodeLanguage::None, false, content, ctx)
    }

    /// The code `content`, written as `block`. Its lines have numbers if
    /// `linenos`.
    fn code(
        &self,
        block: &Block,
        language: CodeLanguage,
        linenos: bool,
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
            linenos,
            lineno_start: None,
            emphasize_lines: Vec::new(),
            force: false,
            span: self.lines.rest_of_line(block.start(), ctx),
        }))
    }
}

/// What `info`, the text behind an opening fence, names: its first word.
pub(super) fn first_word(info: &str) -> &str {
    info.split_whitespace().next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::markdown;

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
        assert_eq!(first_word(" \u{a0}"), "");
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
    fn test_the_lines_of_a_chosen_language_have_numbers() {
        // Given — the language as written, and that in force where none is
        let config = "myst: {number_code_blocks: [py, C]}";
        let fences = "```py\n```\n```PY\n```\n```\n```\n```{highlight} C\n```\n~~~\n~~~\n    a\n";

        // When
        let nodes = markdown(&format!("---\n{config}\n---\n{fences}"));
        let other = markdown("---\nmyst: {number_code_blocks: [default]}\n---\n```\n```\n");

        // Then
        let numbered = |nodes: &[Node]| {
            let blocks = nodes.iter().filter_map(|node| match node {
                Node::Directive {
                    directive: Directive::CodeBlock(block),
                    ..
                } => Some(block.linenos),
                _ => None,
            });
            blocks.collect::<Vec<_>>()
        };
        assert_eq!(numbered(&nodes), [true, false, false, true, false]);
        assert_eq!(numbered(&other), [true]);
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
