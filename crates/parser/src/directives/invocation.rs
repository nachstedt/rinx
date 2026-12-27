//! What every directive is interpreted from: its block, already split into
//! arguments, options and content the way docutils splits it.
//!
//! The split belongs to the syntax a directive is written in — for
//! reStructuredText, [`super::rst_block`] — and the [`DirectiveInvocation`] it
//! yields is what every `interpret_*` reads, so one signature serves them all
//! and no directive splits its own block, or looks at how it is spelled.

use std::ops::Range;

use crate::context::{ParseCtx, SectionTitles};
use crate::diagnostics::Diagnostics;
use crate::document_head::DocumentHead;
use crate::example_pair::ExamplePair;
use crate::indent::{indent_width, strip_indent};
use crate::myst::fence_source;
use crate::section_levels::SectionLevels;
use rinx_ast::{Directive, Node, SourceFormat, Span};
use rinx_markdown::Fence;

use super::body::DirectiveContent;
use super::error_node::unknown_directive;
use super::options::OptionLine;

/// A directive as its author wrote it.
///
/// Lent by the reader and copied only where a node quotes it, which few do.
#[derive(Debug, Clone, Copy)]
pub(in crate::directives) struct DirectiveSource<'a>(WrittenAs<'a>);

/// What a directive's source is made of.
#[derive(Debug, Clone, Copy)]
enum WrittenAs<'a> {
    /// The lines from the one its name stands on, which may end with blank ones.
    Lines(&'a [&'a str]),
    /// A fence of Markdown.
    Fence(&'a Fence<'a>),
}

impl<'a> DirectiveSource<'a> {
    /// The source on `lines`, which may end with blank ones.
    pub(in crate::directives) const fn new(lines: &'a [&'a str]) -> Self {
        Self(WrittenAs::Lines(lines))
    }

    /// The source written as `fence`.
    pub(in crate::directives) const fn of_fence(fence: &'a Fence<'a>) -> Self {
        Self(WrittenAs::Fence(fence))
    }

    /// The directive as its author wrote it, but without what its place in the
    /// document adds: the indentation of its first line, taken off every line,
    /// and blanks at the end of lines and of the whole. So moving the directive
    /// up or down does not change it. Indenting it otherwise can: tabs
    /// are expanded by column before it is read.
    pub(in crate::directives) fn quoted(self) -> String {
        let lines = match self.0 {
            WrittenAs::Lines(lines) => lines,
            WrittenAs::Fence(fence) => return fence_source(fence),
        };
        let indent = lines.first().map_or(0, |line| indent_width(line));
        let mut quoted = String::new();
        for line in lines {
            let line = line.trim_end();
            quoted.push_str(strip_indent(line, indent.min(indent_width(line))));
            quoted.push('\n');
        }
        quoted.truncate(quoted.trim_end().len());
        quoted
    }
}

/// One directive as written, split by its spec's shape.
///
/// Its lines are the *block*: index 0 is the text beside the directive's name,
/// index `i` the `i`-th line below that, unindented — docutils' `indented`
/// block. [`Self::options`] and every position read off
/// [`Self::lines`] are in that index space, positioned by [`Self::ctx`].
pub(in crate::directives) struct DirectiveInvocation<'a, 'c> {
    /// The directive's name: as written, but in the letter case
    /// its spec lists it in.
    pub(in crate::directives) name: &'a str,
    /// The whole line the directive opens on, for a diagnostic about the directive itself.
    pub(in crate::directives) span: Option<Span>,
    /// The arguments, as many as were written and the shape accepts; a
    /// missing one has been reported and is absent.
    pub(in crate::directives) arguments: Vec<String>,
    /// The block lines the arguments were read from, for a directive reading
    /// one entry per line of its argument (`.. index::`, a domain object's
    /// signatures) with each line's position.
    pub(in crate::directives) argument_lines: Range<usize>,
    /// The option lines, in block index space.
    pub(in crate::directives) options: Vec<OptionLine>,
    /// The block lines the options were read from, continuations included.
    pub(in crate::directives) option_lines: Range<usize>,
    /// Every line of the block, unindented.
    pub(in crate::directives) lines: Vec<String>,
    /// Positions [`Self::lines`]; takes no section titles, as docutils'
    /// nested parse of a directive's content does not.
    pub(in crate::directives) ctx: ParseCtx<'c>,
    /// The index of the content's first line within [`Self::lines`].
    pub(in crate::directives) content_start: usize,
    /// Whether section titles are allowed where the directive stands.
    pub(in crate::directives) enclosing_titles: SectionTitles,
    /// The head of the document, when the directive stands at it.
    pub(in crate::directives) enclosing_head: Option<&'c DocumentHead>,
    /// The `.. markup-example::` whose content the directive stands in, itself
    /// and not something else there.
    pub(in crate::directives) enclosing_pair: Option<&'c ExamplePair>,
    /// The directive as written, for a node that quotes it back.
    pub(in crate::directives) source: DirectiveSource<'a>,
}

impl<'c> DirectiveInvocation<'_, 'c> {
    /// The span of the content's first line, or of the marker when there is
    /// no content: for a node standing for the content, or a finding inside it
    /// that no longer knows its own line, such as a list table's row.
    ///
    /// A verdict about the directive as a whole is reported on
    /// [`Self::span`] instead, as docutils reports one on the directive's line.
    pub(in crate::directives) fn content_span(&self) -> Option<Span> {
        match self.lines.get(self.content_start) {
            Some(text) => self.ctx.line_span(self.content_start, text),
            None => self.span,
        }
    }

    /// Whether any line of the content has something written on it, as
    /// docutils' `assert_has_content` asks. A comment counts.
    pub(in crate::directives) fn has_content(&self) -> bool {
        let mut lines = self.lines.iter().enumerate().skip(self.content_start);
        lines.any(|(index, line)| !self.option_lines.contains(&index) && !line.trim().is_empty())
    }

    /// The argument at `index`, or the empty string when it was not written.
    pub(in crate::directives) fn argument(&self, index: usize) -> &str {
        self.arguments.get(index).map_or("", String::as_str)
    }

    /// Exactly the characters of the argument, when it is the marker line's
    /// alone: the block's opening line is the text after the directive's name,
    /// positioned by [`Self::ctx`].
    pub(in crate::directives) fn argument_span(&self) -> Option<Span> {
        let opening = self.argument_lines.start;
        let line = self.lines.get(opening)?;
        let argument = line.trim();
        if argument.is_empty() || argument != self.argument(0).trim() {
            return None;
        }
        let start = line.chars().take_while(|c| c.is_whitespace()).count();
        let end = start + argument.chars().count();
        Some(
            self.ctx
                .position(opening, start)?
                .to(self.ctx.position(opening, end)?),
        )
    }

    /// Everything written as arguments, as one text.
    pub(in crate::directives) fn argument_text(&self) -> String {
        self.arguments.join(" ")
    }

    /// Every line below the directive's name, options included, as one text.
    /// Of the blank lines above the first written one, one is kept: it is the
    /// sign that no option block follows.
    pub(in crate::directives) fn body_text(&self) -> String {
        let below = self.lines.get(1..).unwrap_or_default();
        let blank = below.iter().take_while(|line| line.is_empty()).count();
        below[blank.saturating_sub(1)..].join("\n")
    }

    /// The content: the block's lines from its first content line on, with
    /// any option line among them blanked so every index stays the same,
    /// under a context positioned on that first line.
    pub(in crate::directives) fn content(&self) -> DirectiveContent<'c> {
        self.content_from(self.content_start)
    }

    /// The block's lines from `start` on, as [`Self::content`] has them.
    fn content_from(&self, start: usize) -> DirectiveContent<'c> {
        let start = start.min(self.lines.len());
        let lines = self.lines[start..]
            .iter()
            .enumerate()
            .map(|(offset, line)| {
                let index = start + offset;
                if self.option_lines.contains(&index) {
                    String::new()
                } else {
                    line.clone()
                }
            })
            .collect();
        DirectiveContent {
            lines,
            ctx: self.ctx.nested(start, 0),
        }
    }

    /// [`Self::content`] for text that is shown as it is, where a blank line
    /// above counts.
    ///
    /// In Markdown one blank line above the content belongs to the directive, and
    /// any further one to the text, as in `MyST-Parser`. docutils takes all of
    /// them off.
    pub(in crate::directives) fn verbatim_content(&self) -> DirectiveContent<'c> {
        match self.ctx.format() {
            SourceFormat::Rst => self.content(),
            SourceFormat::Markdown => {
                self.content_from(self.content_start.min(self.option_lines.end + 1))
            }
        }
    }

    /// [`Self::content`] under a context that allows section titles exactly
    /// where the directive stands — for a directive that splices its nodes
    /// into the enclosing block, and a domain object, whose content Sphinx
    /// parses with `allow_section_headings=True`.
    pub(in crate::directives) fn content_with_enclosing_titles(&self) -> DirectiveContent<'c> {
        let content = self.content();
        DirectiveContent {
            ctx: content.ctx.with_section_titles(self.enclosing_titles),
            ..content
        }
    }

    /// [`Self::content_with_enclosing_titles`], still at the head of the
    /// document where the directive stands at it — for a directive whose text
    /// is the document's own once spliced in.
    pub(in crate::directives) fn spliced_content(&self) -> DirectiveContent<'c> {
        let content = self.content_with_enclosing_titles();
        DirectiveContent {
            ctx: content.ctx.with_document_head(self.enclosing_head),
            ..content
        }
    }
}

/// The document-wide state every directive's parse may add to.
pub(in crate::directives) struct ParseState<'s> {
    /// The section adornments seen so far, in order.
    pub(in crate::directives) section_levels: &'s mut SectionLevels,
    /// The diagnostics found so far.
    pub(in crate::directives) diagnostics: &'s mut Diagnostics,
}

/// The nodes of a directive yielding exactly one.
pub(in crate::directives) fn single(directive: Directive) -> Vec<Node> {
    vec![Node::directive(directive)]
}

/// The nodes of a directive whose name is no spelling its parser reads back:
/// reported and kept as [`Directive::Unknown`], as a name without a table entry
/// is. The directive table's own tests rule this out.
pub(in crate::directives) fn unknown(
    invocation: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    single(unknown_directive(invocation, &[], state.diagnostics))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::rst_block::test_invocation;
    use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec, OptionSet};
    use rinx_ast::Domain;

    #[test]
    fn test_quoted_leaves_out_only_what_the_place_adds() {
        // Given — a directive indented in its slice, and less indented text
        let lines = ["  .. x:: a", "", "      b  ", "        c", " d", "", ""];

        // When
        let quoted = DirectiveSource::new(&lines).quoted();

        // Then
        assert_eq!(quoted, ".. x:: a\n\n    b\n      c\nd");
        assert_eq!(DirectiveSource::new(&[]).quoted(), "");
    }

    #[test]
    fn test_argument_span_is_the_text_beside_the_name() {
        for (text, expected) in [
            (
                ".. figure-md:: ab c\n\n   .. image:: a.png\n\n   C\n",
                Some((16, 20)),
            ),
            (
                ".. figure-md:: ab\n   c\n\n   .. image:: a.png\n\n   C\n",
                None,
            ),
        ] {
            // Given / When
            let parsed = crate::parse("a.rst", text, &ParseCtx::default());

            // Then
            let Some(Node::Directive {
                directive: Directive::Figure(figure),
                ..
            }) = parsed.document.nodes.first()
            else {
                panic!("a figure: {:?}", parsed.document.nodes);
            };
            let name = figure
                .image
                .name
                .as_ref()
                .and_then(|it| parsed.source_map.name_span(it.id()?));
            let columns = name.map(|it| (it.start.column, it.end.column));
            assert_eq!(columns, expected, "{text}");
        }
    }

    #[test]
    fn test_body_text_keeps_options_indentation_and_one_blank_line_above() {
        // Given
        let spec = DirectiveSpec {
            names: &["x"],
            doc: "A test directive.",
            arguments: Arguments::OPTIONAL_TEXT,
            content: ContentRule::Optional,
            content_hint: None,
            options: OptionSet::NONE,
            accepts_further: true,
        };
        for (body, text) in [
            (&["   :a: b", "", "     c", ""][..], ":a: b\n\n  c"),
            (&["", "", "   c"], "\nc"),
            (&[], ""),
        ] {
            let ctx = ParseCtx::with_domain(Domain::Py);

            // When
            let invocation =
                test_invocation("x", &spec, "a  b", body, &mut Diagnostics::default(), &ctx);

            // Then
            assert_eq!(invocation.body_text(), text);
            assert_eq!(invocation.argument_text(), "a  b");
        }
    }
}
