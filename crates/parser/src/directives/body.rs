//! A directive's content, for an interpreter to parse as blocks or, flattened
//! to plain text, to read as data — `.. csv-table::`'s inline rows. A body kept
//! to be shown back as *source* goes through [`DirectiveContent::literal_text`]
//! instead, which keeps the indentation the flattening does not.

use crate::blocks::{parse_blocks, parse_embedded_rst};
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::embedded_text::EmbeddedText;
use crate::section_levels::SectionLevels;
use rinx_ast::{Node, SourceFormat};

/// A directive's content, unindented, with the context positioned on its
/// first line.
pub(in crate::directives) struct DirectiveContent<'c> {
    /// One entry per source line, blank lines included, so that a line's index
    /// is its offset from the content's first line.
    pub(in crate::directives) lines: Vec<String>,
    /// The context `lines[0]` is positioned by.
    pub(in crate::directives) ctx: ParseCtx<'c>,
}

impl DirectiveContent<'_> {
    /// The same content, before whose blocks no `.. noqa:` can be written: only
    /// one before the directive covers them.
    pub(in crate::directives) fn without_suppression_sites(self) -> Self {
        Self {
            ctx: self.ctx.without_suppression_sites(),
            ..self
        }
    }

    /// Parses the content as body elements, under its own context.
    pub(in crate::directives) fn parse(
        &self,
        section_levels: &mut SectionLevels,
        diagnostics: &mut Diagnostics,
    ) -> Vec<Node> {
        let lines: Vec<&str> = self.lines.iter().map(String::as_str).collect();
        parse_blocks(&lines, section_levels, diagnostics, &self.ctx)
    }

    /// [`Self::parse`] for content whose sections stay inside it, such as a
    /// domain object's.
    ///
    /// Titles in reStructuredText know their level by the adornments of the
    /// whole document. A Markdown heading in the content starts one level below
    /// the section around the directive, however many `#` it has, and none of
    /// them is open below the directive.
    pub(in crate::directives) fn parse_with_own_sections(
        &self,
        section_levels: &mut SectionLevels,
        diagnostics: &mut Diagnostics,
    ) -> Vec<Node> {
        match self.ctx.format() {
            SourceFormat::Rst => {
                section_levels.within_open_section(|levels| self.parse(levels, diagnostics))
            }
            SourceFormat::Markdown => {
                self.parse(&mut section_levels.inside_open_section(), diagnostics)
            }
        }
    }

    /// Parses the content as `format`, whatever the directive is written in:
    /// for one showing how that is written.
    ///
    /// Markdown in a reStructuredText document has its link definitions for
    /// itself, and starts with no front matter.
    pub(in crate::directives) fn parse_as(
        &self,
        format: SourceFormat,
        section_levels: &mut SectionLevels,
        diagnostics: &mut Diagnostics,
    ) -> Vec<Node> {
        match (self.ctx.format(), format) {
            (SourceFormat::Rst, SourceFormat::Rst)
            | (SourceFormat::Markdown, SourceFormat::Markdown) => {
                self.parse(section_levels, diagnostics)
            }
            (SourceFormat::Rst, SourceFormat::Markdown) => {
                let lines: Vec<&str> = self.lines.iter().map(String::as_str).collect();
                let ctx = self.ctx.with_format(format).with_document_head(None);
                parse_blocks(&lines, section_levels, diagnostics, &ctx)
            }
            (SourceFormat::Markdown, SourceFormat::Rst) => {
                let written = EmbeddedText::new(&self.ctx, 0, Vec::new());
                let text = self.lines.join("\n");
                parse_embedded_rst(&text, &written, section_levels, diagnostics, &self.ctx)
            }
        }
    }

    /// The content as the text of a literal block.
    ///
    /// Whatever indentation its lines still share is the text's, as in docutils:
    /// a reader has already taken off what belongs to the directive, which in
    /// reStructuredText is the least of its options and content together.
    pub(in crate::directives) fn literal_text(&self) -> String {
        self.lines.join("\n")
    }
}

/// Flattens a directive body back to plain text, one line per source line
/// with each line's own leading whitespace dropped.
pub(super) fn join_body_lines(body_lines: &[&str]) -> String {
    let mut body = String::new();
    for l in body_lines {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(l.trim_start());
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Directive;

    /// `lines` as the content of a directive in a document at `path`.
    fn content(path: &'static str, lines: &[&str]) -> DirectiveContent<'static> {
        DirectiveContent {
            lines: lines.iter().map(ToString::to_string).collect(),
            ctx: ParseCtx::default().for_document(path),
        }
    }

    #[test]
    fn test_no_comment_is_written_where_it_would_change_the_directive() {
        for (path, source) in [
            ("a.rst", ".. list-table::\n\n   * - a\n"),
            ("a.md", "```{list-table}\n* - a\n```\n"),
            ("a.rst", ".. table::\n\n   = =\n   a b\n   = =\n"),
            ("a.md", "```{table}\n| a |\n|---|\n```\n"),
            ("a.rst", ".. figure:: a.png\n\n   a\n"),
            ("a.md", "```{figure} a.png\na\n```\n"),
            ("a.md", "```{glossary}\na\n  b\n```\n"),
            ("a.rst", ".. rst-example::\n\n   a\n"),
            ("a.md", "```{myst-example}\na\n```\n"),
        ] {
            // Given / When
            let (_, map) = crate::parse_placed(path, source);

            // Then
            let sites = map.suppression_sites().iter();
            let lines: Vec<u32> = sites.map(|site| site.block.start.line).collect();
            assert_eq!(lines, [1], "{path}");
        }
    }

    /// The text a page at `path` shows for the literal directive it holds.
    fn shown_text(path: &str, source: &str) -> String {
        let parsed = crate::parse(path, source, &ParseCtx::default());
        match parsed.document.nodes.first() {
            Some(Node::Directive { directive, .. }) => match directive {
                Directive::CodeBlock(block) => block.content.clone(),
                Directive::RstExample(example) => example.code.content.clone(),
                Directive::DocTest(block) => block.content().body().to_string(),
                other => panic!("a literal directive: {other:?}"),
            },
            other => panic!("a directive: {other:?}"),
        }
    }

    #[test]
    fn test_content_indented_further_than_the_options_keeps_the_rest() {
        for (name, option) in [
            ("code-block", ":caption: C"),
            ("code", ":number-lines:"),
            ("rst-example", ":class: c"),
            ("doctest", ":hide:"),
            ("testcode", ":hide:"),
            ("testoutput", ":hide:"),
            ("testsetup", ":skipif: a"),
            ("testcleanup", ":skipif: a"),
        ] {
            // Given
            let rst = format!(".. {name}::\n   {option}\n\n     a\n\n       b\n");
            let markdown = format!("```{{{name}}}\n{option}\n\n  a\n\n    b\n```\n");

            // When / Then
            assert_eq!(shown_text("a.rst", &rst), "  a\n\n    b", "{name}");
            assert_eq!(shown_text("a.md", &markdown), "  a\n\n    b", "{name}");
        }
    }

    #[test]
    fn test_only_a_fence_keeps_an_indentation_without_options() {
        for name in ["code-block", "rst-example", "testcode"] {
            // Given — in reStructuredText nothing else tells the directive's
            let rst = format!(".. {name}::\n\n     a\n       b\n");
            let markdown = format!("```{{{name}}}\n  a\n    b\n```\n");

            // When / Then
            assert_eq!(shown_text("a.rst", &rst), "a\n  b", "{name}");
            assert_eq!(shown_text("a.md", &markdown), "  a\n    b", "{name}");
        }
    }

    #[test]
    fn test_parse_with_own_sections_closes_the_sections_of_the_content() {
        // Given a page at its second level
        let mut levels = SectionLevels::default();
        levels.of_markdown(1);
        levels.of_markdown(2);
        let mut diagnostics = Diagnostics::default();

        // When
        let nodes =
            content("a.md", &["### a"]).parse_with_own_sections(&mut levels, &mut diagnostics);

        // Then
        assert!(
            matches!(nodes[0], Node::Heading { level: 3, .. }),
            "{nodes:?}"
        );
        assert!(diagnostics.is_empty());
        assert_eq!(
            levels.of_markdown(3).level,
            3,
            "none of them is open any more"
        );
    }

    #[test]
    fn test_parse_as_reads_rst_in_either_format() {
        for path in ["a.rst", "a.md"] {
            // Given
            let content = content(path, &["``a``"]);

            // When
            let nodes = content.parse_as(
                SourceFormat::Rst,
                &mut SectionLevels::default(),
                &mut Diagnostics::default(),
            );

            // Then
            let Node::Paragraph { content, .. } = &nodes[0] else {
                panic!("a paragraph: {nodes:?}");
            };
            assert_eq!(
                content[..],
                [rinx_ast::InlineNode::Literal("a".to_string())],
                "{path}"
            );
        }
    }

    #[test]
    fn test_join_body_lines_with_empty_input() {
        // Given
        let input: &[&str] = &[];
        // When
        let result = join_body_lines(input);
        // Then
        assert_eq!(result, "");
    }

    #[test]
    fn test_join_body_lines_with_single_line() {
        // Given
        let input = vec!["   hello"];
        // When
        let result = join_body_lines(&input);
        // Then
        assert_eq!(result, "hello");
    }

    #[test]
    fn test_join_body_lines_with_multiple_lines() {
        // Given
        let input = vec!["   line1", "  line2", "line3"];
        // When
        let result = join_body_lines(&input);
        // Then
        assert_eq!(result, "line1\nline2\nline3");
    }
}
