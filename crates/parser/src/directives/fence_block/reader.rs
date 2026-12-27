//! Splitting the lines of a directive's fence, by MyST-Parser's own rule
//! (`parse_directive_text`) over the directive's [`DirectiveSpec`].
//!
//! The argument is the opening line alone. Options are looked for only when the
//! directive takes any, and stand directly below it. When it takes no argument,
//! the text of the opening line is the start of the content.
//!
//! The lines of a fence may each stand at another column, as `> a` and `>a` do
//! in a quote, which [`FenceBlock::shifts`] says for its context.

use std::ops::Range;

use rinx_ast::{Diagnostic, DiagnosticCode, Span};
use rinx_markdown::{Attribute, Fence, TextLine};

use super::attribute_options::{UnusedAttribute, attribute_options};
use super::marker::FenceMarker;
use super::options::find_options;
use super::yaml::read_options;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::{DirectiveInvocation, DirectiveSource};
use crate::directives::options::OptionLine;
use crate::directives::shape::{SplitBlock, invoke_directive};
use crate::directives::spec::DirectiveSpec;
use crate::line_shifts::LineShifts;

/// One line of a directive's block.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FenceLine {
    pub(super) text: String,
    /// The characters of the source before the text, less the spaces in it that
    /// stand for a part of a tab: how far it is from column 0.
    start: (usize, usize),
    /// The characters taken off the text since it was split off the source.
    pub(super) cut: usize,
}

impl FenceLine {
    /// `text` at the start of its line.
    pub(super) fn new(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }

    /// The column of its first character, and the index of the character
    /// written there.
    const fn written_at(&self) -> (usize, usize) {
        (self.start.0, self.start.1 + self.cut)
    }

    /// `line` of a fence's content. A blank one is empty.
    fn of(line: &TextLine<'_>) -> Self {
        let written = line.slice.text;
        let text = if written.trim().is_empty() {
            String::new()
        } else {
            " ".repeat(line.padding) + written
        };
        Self {
            text,
            start: (line.padding, line.slice.column),
            cut: 0,
        }
    }
}

/// The lines of `fence`'s content, the first of them `first_line`, and how far
/// they stand from where their number says, under `ctx`.
pub(super) fn content_lines(
    fence: &Fence<'_>,
    first_line: usize,
    ctx: &ParseCtx<'_>,
) -> (Vec<String>, LineShifts) {
    let lines: Vec<FenceLine> = fence.content.lines().iter().map(FenceLine::of).collect();
    let shifts = ctx.line_shifts(first_line, lines.iter().map(FenceLine::written_at));
    let lines = lines.into_iter().map(|line| line.text).collect();
    (lines, shifts)
}

/// A directive written as a fence.
pub(super) struct FenceBlock<'f> {
    fence: &'f Fence<'f>,
    marker: FenceMarker<'f>,
    /// The opening line, for a diagnostic about the directive itself.
    span: Option<Span>,
    /// The text behind the name, then the lines of the content.
    lines: Vec<FenceLine>,
    /// The first line that is no option.
    options_end: usize,
    /// The options, or why they cannot be read.
    options: Vec<OptionLine>,
    problems: Vec<OptionProblem>,
    takes_arguments: bool,
    /// How many of the lines stand above the opening line, for its attributes.
    above: usize,
    /// The attributes that set no option, and why.
    unused: Vec<UnusedAttribute<'f>>,
}

/// What is wrong with an option block, and the line it is reported on.
#[derive(Debug, PartialEq, Eq)]
struct OptionProblem {
    code: DiagnosticCode,
    message: String,
    line_index: usize,
}

impl<'f> FenceBlock<'f> {
    /// The directive `marker` opens, split by `spec`, or left as it is without
    /// one (see `ResolvedDirective::with_spec`).
    pub(super) fn split(
        fence: &'f Fence<'f>,
        marker: FenceMarker<'f>,
        span: Option<Span>,
        spec: Option<&DirectiveSpec<'_>>,
    ) -> Self {
        let argument = FenceLine::new(marker.argument.text.to_string());
        let below = fence.content.lines().iter().map(FenceLine::of);
        let mut block = Self {
            fence,
            marker,
            span,
            lines: std::iter::once(argument).chain(below).collect(),
            options_end: 1,
            options: Vec::new(),
            problems: Vec::new(),
            takes_arguments: spec.is_none_or(|spec| spec.arguments.takes_any()),
            above: 0,
            unused: Vec::new(),
        };
        if spec.is_some_and(DirectiveSpec::takes_options) {
            block.read_options(marker.name);
        }
        let written = block.lines.iter().rposition(|line| !line.text.is_empty());
        let end = written.map_or(1, |last| last + 1).max(block.options_end);
        block.lines.truncate(end);
        block
    }

    /// Reads the options of the directive called `name`.
    fn read_options(&mut self, name: &str) {
        let found = find_options(&mut self.lines);
        self.options_end = found.end;
        match read_options(&found.yaml_lines(&self.lines)) {
            Ok(read) => {
                self.options = read
                    .options
                    .into_iter()
                    .map(|option| found.option_line(option, &self.lines))
                    .collect();
                self.problems
                    .extend(read.comments.first().map(|&line_index| OptionProblem {
                        code: DiagnosticCode::DirectiveOptionComment,
                        message: format!(
                            "{name}: a '#' starts a comment among the options; \
                             quote a value that holds one"
                        ),
                        line_index,
                    }));
            }
            Err(error) => self.problems.push(OptionProblem {
                code: DiagnosticCode::DirectiveInvalidOptions,
                message: format!("{name}: {}, so all options were ignored", error.problem),
                line_index: error.line_index,
            }),
        }
    }

    /// Adds the options that `attributes`, which stand on lines above the fence,
    /// set of the directive `spec` is of. Those written in the fence count more, as
    /// they are below.
    ///
    /// The lines of the block then start with those of the attributes, empty here,
    /// so that an option from there has a place like any other.
    pub(super) fn add_attributes(
        &mut self,
        attributes: &[&'f Attribute],
        spec: &DirectiveSpec<'_>,
    ) {
        let opening = self.fence.marker.line;
        let Some(first) = attributes.first().map(|first| first.span.start.line) else {
            return;
        };
        if first >= opening || self.has_unreadable_options() {
            return;
        }
        self.above = opening - first;
        for option in &mut self.options {
            option.move_down(self.above);
        }
        for problem in &mut self.problems {
            problem.line_index += self.above;
        }
        self.options_end += self.above;
        self.lines[0].start = (0, self.marker.argument.column);
        let above = std::iter::repeat_with(FenceLine::default).take(self.above);
        self.lines.splice(0..0, above);

        let (read, unused) = attribute_options(attributes, &self.options, self.marker.name, spec);
        self.unused = unused;
        let mut options: Vec<OptionLine> = read
            .iter()
            .map(|option| option.option_line(first))
            .collect();
        options.append(&mut self.options);
        self.options = options;
    }

    /// Whether the options in the fence cannot be read, which is reported to
    /// leave out all of them.
    fn has_unreadable_options(&self) -> bool {
        let code = DiagnosticCode::DirectiveInvalidOptions;
        self.problems.iter().any(|problem| problem.code == code)
    }

    /// The first of the lines, counted where the fence stands.
    const fn first_line(&self) -> usize {
        self.fence.marker.line - self.above
    }

    /// The column that the first of the lines starts at.
    const fn first_column(&self) -> usize {
        if self.above == 0 {
            self.marker.argument.column
        } else {
            0
        }
    }

    /// How far the lines stand from where their number says, under `ctx`, the
    /// context of the fence.
    pub(super) fn shifts(&self, ctx: &ParseCtx<'_>) -> LineShifts {
        let starts = self.lines.iter().map(FenceLine::written_at);
        ctx.line_shifts(self.first_line(), starts)
    }

    /// The invocation of the directive, known as `name`. `ctx` is the context of
    /// the fence, moved by [`Self::shifts`].
    pub(super) fn invoke<'a, 'c>(
        self,
        name: &'a str,
        spec: Option<&DirectiveSpec<'_>>,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'c>,
    ) -> DirectiveInvocation<'a, 'c>
    where
        'f: 'a,
    {
        let first_line = self.first_line();
        let argument_column = self.first_column();
        let block_ctx = ctx.hanging(first_line, argument_column, 0);
        for problem in self.problems {
            let line = &self.lines[problem.line_index].text;
            diagnostics.push(Diagnostic::at(
                problem.code,
                problem.message,
                block_ctx.line_span(problem.line_index, line),
            ));
        }
        for unused in &self.unused {
            diagnostics.push(unused.diagnostic(ctx));
        }
        let lines: Vec<String> = self.lines.into_iter().map(|line| line.text).collect();
        let (argument_lines, content_from) =
            argument_and_content(&lines, self.above, self.options_end, self.takes_arguments);
        let block = SplitBlock {
            span: self.span,
            first_line,
            argument_column,
            indent: 0,
            argument_lines,
            options: self.options,
            option_lines: self.above + 1..self.options_end,
            content_start: content_from,
            lines,
            source: DirectiveSource::of_fence(self.fence),
        };
        invoke_directive(name, spec, block, diagnostics, ctx)
    }
}

/// The lines of the argument, and the first of the content. The opening line is
/// that at `opening`.
///
/// Text on the opening line of a directive without arguments is the first line
/// of its content. Options between it and the rest leave a blank there, which
/// ends its paragraph; in MyST-Parser that goes on, with a warning.
///
/// All blank lines above the content are left out, not just the one MyST-Parser
/// drops. Only text shown as it is can tell them apart, for which
/// [`DirectiveInvocation::verbatim_content`] has them.
fn argument_and_content(
    lines: &[String],
    opening: usize,
    options_end: usize,
    takes_arguments: bool,
) -> (Range<usize>, usize) {
    let has_text = lines.get(opening).is_some_and(|line| !line.is_empty());
    if has_text && !takes_arguments {
        return (opening..opening, opening);
    }
    let blank = lines[options_end.min(lines.len())..]
        .iter()
        .take_while(|line| line.trim().is_empty())
        .count();
    (
        opening..opening + usize::from(has_text),
        options_end + blank,
    )
}

#[cfg(test)]
mod tests {
    use super::super::marker::read_fence_marker;
    use super::*;
    use crate::directives::spec::directive_spec;
    use rinx_ast::Domain;
    use rinx_markdown::{BlockKind, Options, parse};

    /// What `check` finds in the invocation of the directive called `name` that
    /// `text`, a fence, writes.
    fn with_invocation(
        name: &str,
        text: &str,
        check: impl FnOnce(&DirectiveInvocation<'_, '_>, Vec<(&'static str, u32, u32)>),
    ) {
        let text = format!("{text}\n");
        let document = parse(&text, &Options::myst(9));
        let mut block = &document.blocks[0];
        while let BlockKind::BlockQuote(inner) = &block.kind {
            block = &inner[0];
        }
        let BlockKind::Fence(fence) = &block.kind else {
            panic!("a fence: {block:?}");
        };
        let marker = read_fence_marker(&fence.info).expect("a directive");
        let spec = directive_spec(name, Domain::Py);
        let ctx = ParseCtx::default().for_document("a.md");
        let split = FenceBlock::split(fence, marker, None, spec);
        let shifts = split.shifts(&ctx);
        let ctx = ctx.with_line_shifts(&shifts);
        let mut diagnostics = Diagnostics::default();
        let invocation = split.invoke(name, spec, &mut diagnostics, &ctx);
        let reported = diagnostics
            .iter()
            .map(|diagnostic| {
                let start = diagnostic
                    .span
                    .map_or((0, 0), |span| (span.start.line, span.start.column));
                (diagnostic.code.as_str(), start.0, start.1)
            })
            .collect();
        check(&invocation, reported);
    }

    #[test]
    fn test_a_fence_is_split_into_argument_options_and_content() {
        // Given
        let text = "```{figure} a.png\n:alt: b\n\nCaption\n\n```";

        // When
        with_invocation("figure", text, |invocation, reported| {
            // Then
            assert_eq!(invocation.arguments, ["a.png"]);
            assert_eq!(invocation.options[0].name, "alt");
            assert_eq!(invocation.option_lines, 1..2);
            assert_eq!(invocation.content().lines, ["Caption"]);
            assert_eq!(reported, []);
        });
    }

    #[test]
    fn test_the_opening_line_starts_the_content_without_arguments() {
        for (text, content) in [
            ("```{note} a\nb\n```", &["a", "b"][..]),
            ("```{note}\n\n\nb\n```", &["b"]),
            ("```{note} a\n:name: x\nb\n```", &["a", "", "b"]),
            ("```{note}\n---\nname: x\n--- b\nc\n```", &["b", "c"]),
            ("```{note}\n```", &[]),
        ] {
            // Given / When
            // A callout without content is reported; a `dropdown` is complete.
            let name = if content.is_empty() {
                "dropdown"
            } else {
                "note"
            };
            with_invocation(name, text, |invocation, reported| {
                // Then
                assert_eq!(invocation.content().lines, content, "{text}");
                assert_eq!(reported, [], "{text}");
            });
        }
    }

    #[test]
    fn test_verbatim_content_leaves_out_one_blank_line() {
        for (name, text, content) in [
            ("code", "```{code}\n\n\n\nb\n```", &["", "", "b"][..]),
            ("code", "```{code}\n:name: x\n\n\nb\n```", &["", "b"]),
            ("code", "```{code}\n:name: x\nb\n```", &["b"]),
            ("code", "```{code}\n\n\n```", &[]),
            (
                "note",
                "```{note} a\n:name: x\n\nb\n```",
                &["a", "", "", "b"],
            ),
        ] {
            // Given / When
            with_invocation(name, text, |invocation, _| {
                // Then
                assert_eq!(invocation.verbatim_content().lines, content, "{text}");
            });
        }
    }

    #[test]
    fn test_positions_follow_the_start_of_each_line() {
        // Given lines standing at columns 2, 1 and, behind dashes, further in
        let text = "> ```{note}\n>---\n> name: x\n> --- b\n>c\n> ```";

        // When
        with_invocation("note", text, |invocation, _| {
            // Then
            let place = |line, column| {
                let position = invocation.ctx.position(line, column).unwrap().position;
                (position.line, position.column)
            };
            assert_eq!(place(1, 0), (2, 2));
            assert_eq!(place(2, 6), (3, 9));
            assert_eq!(place(3, 0), (4, 7));
            assert_eq!(place(4, 0), (5, 2));
        });
    }

    #[test]
    fn test_options_that_are_no_yaml_are_reported_and_left_out() {
        // Given
        let text = "```{note}\n:name: x\n:class\ntext\n```";

        // When
        with_invocation("note", text, |invocation, reported| {
            // Then
            assert!(invocation.options.is_empty());
            assert_eq!(invocation.content().lines, ["text"]);
            assert_eq!(reported, [("directive.invalid-options", 3, 1)]);
        });
    }

    #[test]
    fn test_a_comment_among_the_options_is_reported_once() {
        // Given
        let text = "```{note}\n:name: x # y\n:class: z # y\ntext\n```";

        // When
        with_invocation("note", text, |invocation, reported| {
            // Then
            assert_eq!(invocation.options[0].value, "x");
            assert_eq!(reported, [("directive.option-comment", 2, 1)]);
        });
    }

    #[test]
    fn test_without_a_spec_every_line_below_is_content() {
        // Given
        let text = "```{nonesuch} a b\n:c: d\n```";

        // When
        with_invocation("nonesuch", text, |invocation, _| {
            // Then
            assert_eq!(invocation.arguments, ["a b"]);
            assert_eq!(invocation.content().lines, [":c: d"]);
        });
    }

    #[test]
    fn test_argument_and_content_skips_blank_lines() {
        // Given
        let lines = ["a", ":b: c", "", "", "d"].map(String::from);

        // When / Then
        assert_eq!(argument_and_content(&lines, 0, 2, true), (0..1, 4));
        assert_eq!(argument_and_content(&lines, 0, 2, false), (0..0, 0));
        assert_eq!(
            argument_and_content(&[String::new()], 0, 1, true),
            (0..0, 1)
        );
        // The same below two lines.
        let lower = [vec![String::new(); 2], lines.to_vec()].concat();
        assert_eq!(argument_and_content(&lower, 2, 4, true), (2..3, 6));
        assert_eq!(argument_and_content(&lower, 2, 4, false), (2..2, 2));
    }
}
