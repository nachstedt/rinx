//! Directives, and reStructuredText embedded as one.

use rinx_ast::{BlockKind as SyntaxBlockKind, Node, Span, TokenKind, TokenModifiers};
use rinx_markdown::{Attribute, Block, Fence, FenceCharacter};

use super::blocks::Lowering;
use crate::blocks::parse_embedded_rst;
use crate::context::ParseCtx;
use crate::directives::{FenceMarker, parse_fence_directive};
use crate::embedded_text::EmbeddedText;

/// The name of the fence whose content is reStructuredText.
///
/// MyST-Parser treats it before any directive, so it is in no table of them,
/// takes no options and passes over what stands behind its name. Not so for a
/// fence of colons, whose content is Markdown: there it is as unknown.
const EVAL_RST: &str = "eval-rst";

impl Lowering<'_, '_> {
    /// The nodes of the directive `fence`, which is `block`, names in `marker`.
    /// The `attributes` above it are options of it.
    pub(super) fn directive(
        &mut self,
        block: &Block,
        fence: &Fence,
        marker: FenceMarker<'_>,
        attributes: &[&Attribute],
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::Directive, extent);
        ctx.record_token(
            TokenKind::Directive,
            TokenModifiers::NONE,
            marker_span(fence, marker, ctx),
        );
        if marker.name == EVAL_RST && marker.is_braced && fence.character != FenceCharacter::Colon {
            return self.embedded_rst(fence, ctx);
        }
        let opening = self.lines.rest_of_line(block.start(), ctx);
        parse_fence_directive(
            fence,
            marker,
            attributes,
            opening,
            self.section_levels,
            self.diagnostics,
            ctx,
        )
    }

    /// The blocks of the content of `fence`, read as reStructuredText.
    fn embedded_rst(&mut self, fence: &Fence, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let lines = fence.content.lines().iter();
        // The spaces standing for a part of a tab are before the slice.
        let starts = lines.map(|line| line.slice.column.cast_signed() - line.padding.cast_signed());
        let written = EmbeddedText::new(ctx, fence.marker.line + 1, starts.collect());
        parse_embedded_rst(
            &fence.content.joined(),
            &written,
            self.section_levels,
            self.diagnostics,
            ctx,
        )
    }
}

/// Where the name `marker` stands, with its braces if it has some: what an editor colours, as
/// it does the marker of a reStructuredText directive.
fn marker_span(fence: &Fence, marker: FenceMarker<'_>, ctx: &ParseCtx<'_>) -> Option<Span> {
    let line = fence.info.line;
    let end = marker.column + marker.width();
    Some(
        ctx.position(line, marker.column)?
            .to(ctx.position(line, end)?),
    )
}

#[cfg(test)]
mod tests {
    use rinx_ast::{Directive, InlineNode};

    use super::*;
    use crate::myst::test_support::{extended_reported, markdown, reported};

    /// What the only node of `text`, an unknown directive, quotes.
    fn quoted(text: &str) -> String {
        match markdown(text).as_slice() {
            [
                Node::Directive {
                    directive: Directive::Unknown { source, .. },
                    ..
                },
            ] => source.clone(),
            nodes => panic!("an error block: {nodes:?}"),
        }
    }

    #[test]
    fn test_an_error_block_quotes_the_fence_as_written() {
        // Given — as a text and as it is quoted
        for (text, expected) in [
            ("```{x} A\n:class: b\n\n*c*\n```\n", None),
            ("~~~~{x}\n~~~\n", None),
            ("  ```{x}  \n    a\n  ```  \n", Some("```{x}\n  a\n```")),
            ("```{}\n```\n", None),
        ] {
            // When / Then
            assert_eq!(quoted(text), expected.unwrap_or(text.trim_end()), "{text}");
            assert_eq!(reported(text)[0].0, "directive.unknown", "{text}");
        }
    }

    #[test]
    fn test_a_directive_may_yield_several_nodes_or_none() {
        // Given
        let text = "a\n\n```{if-builder} html\nb\n\nc\n```\n\n```{if-builder} pdf\nd\n```\n\ne\n";

        // When
        let nodes = markdown(text);

        // Then
        let texts: Vec<_> = nodes
            .iter()
            .map(|node| match node {
                Node::Paragraph { content, .. } => content.clone(),
                node => panic!("a paragraph: {node:?}"),
            })
            .collect();
        let expected = ["a", "b", "c", "e"].map(|text| vec![InlineNode::Text(text.to_string())]);
        assert_eq!(texts, expected);
    }

    /// The level of each heading of `text`, wherever it stands.
    fn levels(text: &str) -> Vec<u8> {
        let mut levels = Vec::new();
        rinx_ast::walk_nodes(&markdown(text), &mut |node| {
            if let Node::Heading { level, .. } = node {
                levels.push(*level);
            }
        });
        levels
    }

    #[test]
    fn test_blank_lines_above_code_are_lines_of_it_but_for_the_first() {
        // Given a language, options, and what Sphinx shows below two blank lines
        // more than the one that ends the options
        for (language, options, expected) in [
            ("python", "", "\n\n  a\n  b"),
            ("c", ":lineno-start: 5\n", "\n\n  a\n  b"),
            ("", ":linenos:\n:emphasize-lines: 1\n", "\n\n  a\n  b"),
            ("python", ":dedent: 2\n", "\n\na\nb"),
            ("python", ":dedent:\n", "\n\na\nb"),
            // Pygments drops them.
            ("text", ":linenos:\n:emphasize-lines: 1\n", "  a\n  b"),
            ("bash", ":dedent: 2\n", "a\nb"),
        ] {
            let text = format!("```{{code-block}} {language}\n{options}\n\n\n  a\n  b\n```\n");

            // When
            let nodes = markdown(&text);

            // Then
            let [
                Node::Directive {
                    directive: Directive::CodeBlock(block),
                    ..
                },
            ] = &nodes[..]
            else {
                panic!("a code block: {nodes:?}");
            };
            assert_eq!(block.content, expected, "{text}");
        }
    }

    #[test]
    fn test_an_eval_rst_between_colons_is_an_unknown_directive() {
        // Given
        let reported =
            |fence: &str| extended_reported(&format!("{fence}{{eval-rst}}\n*a*\n{fence}\n"));

        // When / Then
        assert_eq!(reported("```"), []);
        assert_eq!(reported(":::"), [("directive.unknown", 1, 1)]);
    }

    #[test]
    fn test_titles_in_an_eval_rst_lie_below_the_section_around() {
        // Given two blocks, each with an order of adornments of its own
        let text = "# A\n\n```{eval-rst}\nB\n-\n\nC\n=\n```\n\n## D\n\n```{eval-rst}\nE\n=\n```\n";

        // When / Then
        assert_eq!(levels(text), [1, 2, 3, 2, 3]);
        assert_eq!(reported(text), []);
    }

    #[test]
    fn test_an_eval_rst_shares_what_it_defines_with_the_document() {
        // Given
        let text = "```{eval-rst} ignored\n.. |x| replace:: y\n.. role:: r(code)\n```\n\n> ```{eval-rst}\n> |x| :r:`a`\n> ```\n";

        // When / Then
        assert_eq!(reported(text), []);
        assert!(format!("{:?}", markdown(text)).contains("Text(\"y\")"));
    }

    #[test]
    fn test_a_default_role_ends_with_its_eval_rst() {
        // Given a default role, written directly, in a nested directive and in a
        // block of its own, each before a use of the default role
        let used = "```{eval-rst}\n`y`\n```\n";
        for (setting, math) in [
            ("```{eval-rst}\n.. default-role:: math\n\n`x`\n```\n", 1),
            (
                "```{eval-rst}\n.. note::\n\n   .. default-role:: math\n\n`x`\n```\n",
                1,
            ),
            (
                "> - ```{eval-rst}\n>   .. default-role:: math\n>   ```\n",
                0,
            ),
            ("```{rst-example}\n.. default-role:: math\n\n`x`\n```\n", 1),
            // One set in Markdown is that of every text below.
            ("```{default-role} math\n```\n", 2),
        ] {
            let text = format!("{setting}\n{used}\n{used}");

            // When
            let nodes = format!("{:?}", markdown(&text));

            // Then
            assert_eq!(nodes.matches("Math").count(), math, "{text}{nodes}");
        }
    }

    #[test]
    fn test_an_eval_rst_reports_where_the_text_stands() {
        // Given a role behind a tab, on lines standing at columns 2 and 1
        let text = "> ```{eval-rst}\n> a\n>\t:nonesuch:`b`\n>*\t:nonesuch:`c`\n> ```\n";

        // When / Then
        let places: Vec<_> = reported(text)
            .iter()
            .map(|&(_, line, column)| (line, column))
            .collect();
        assert!(places.contains(&(3, 3)), "{places:?}");
        assert!(places.contains(&(4, 4)), "{places:?}");
    }
}
