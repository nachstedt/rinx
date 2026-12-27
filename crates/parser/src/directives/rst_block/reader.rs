//! Splitting a reStructuredText directive's block, by docutils' own rule
//! (`RSTState.parse_directive_block`) over the directive's [`DirectiveSpec`]:
//! whether it takes arguments, options and content.
//!
//! The block is the text after the marker's `::` and the indented lines below
//! it. When the directive takes arguments or options, its first lines up to a
//! blank one are the *argument block*, and the option lines — from the first
//! field marker in it — are taken off its end; a directive taking no argument
//! reads whatever text is left there as the start of its content. What is left
//! of the argument block are its arguments, which
//! [`invoke_directive`](crate::directives::shape::invoke_directive) holds to
//! the spec, as it does for every syntax.
//!
//! One leniency is this build's own: option lines followed, before any blank
//! line, by text that is no option end the options there, and the text starts
//! the content. docutils refuses such a block as an invalid option block.

use std::ops::Range;

use rinx_ast::Span;

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::{DirectiveInvocation, DirectiveSource};
use crate::directives::options::OptionLine;
use crate::directives::placed_text::PlacedText;
use crate::directives::shape::{SplitBlock, invoke_directive};
use crate::directives::spec::DirectiveSpec;
use crate::indent::{common_indent, strip_indent};

use super::body::DirectiveBody;
use super::option_lines::{is_field_marker, scan_option_lines};

/// A directive as its marker and the lines below it.
pub(in crate::directives) struct RstBlock<'b, 'a> {
    /// The marker's index within the slice the directive was found in.
    pub(in crate::directives) index: usize,
    /// The whole marker line, for a diagnostic about the directive itself.
    pub(in crate::directives) span: Option<Span>,
    /// What follows its `::`, blanks aside.
    pub(in crate::directives) argument: PlacedText<'b>,
    /// The lines below it.
    pub(in crate::directives) body: &'b DirectiveBody<'a>,
    /// All of it as written.
    pub(in crate::directives) source: DirectiveSource<'a>,
}

/// The directive called `name` that `block` writes, split by `spec`, or left
/// as it is without one (see `ResolvedDirective::with_spec`).
///
/// `ctx` is the context the marker line was read in.
pub(in crate::directives) fn read_directive_block<'a, 'c>(
    name: &'a str,
    spec: Option<&DirectiveSpec<'_>>,
    block: &RstBlock<'_, 'a>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'c>,
) -> DirectiveInvocation<'a, 'c> {
    let indent = common_indent(&block.body.lines);
    let lines = block_lines(block, indent);
    let parts = spec.map_or_else(
        || locate_unsplit_parts(&lines),
        |spec| locate_parts(&lines, spec),
    );
    let block = SplitBlock {
        span: block.span,
        first_line: block.index,
        argument_column: block.argument.column,
        indent,
        lines,
        argument_lines: parts.arguments,
        options: parts.options,
        option_lines: parts.option_lines,
        content_start: parts.content_start,
        source: block.source,
    };
    invoke_directive(name, spec, block, diagnostics, ctx)
}

/// The block's lines in its own index space: the text after the `::` first,
/// then one line per source line below the marker, with `indent` characters
/// stripped.
fn block_lines(block: &RstBlock<'_, '_>, indent: usize) -> Vec<String> {
    let mut lines = vec![block.argument.text.to_string()];
    lines.extend(std::iter::repeat_n(
        String::new(),
        block.body.first_line_offset,
    ));
    lines.extend(block.body.lines.iter().map(|line| {
        if line.trim().is_empty() {
            String::new()
        } else {
            strip_indent(line, indent).to_string()
        }
    }));
    lines
}

/// Where a block's arguments, options and content lie.
struct PartRanges {
    /// The lines holding the arguments.
    arguments: Range<usize>,
    /// The options, in block index space.
    options: Vec<OptionLine>,
    /// The lines the options were read from.
    option_lines: Range<usize>,
    /// The content's first line.
    content_start: usize,
}

/// The parts of `lines` of a directive without a spec: the argument beside its name, and
/// every line below that is content.
fn locate_unsplit_parts(lines: &[String]) -> PartRanges {
    let has_argument = lines.first().is_some_and(|line| !line.is_empty());
    PartRanges {
        arguments: 0..usize::from(has_argument),
        options: Vec::new(),
        option_lines: 1..1,
        content_start: skip_blank_lines(lines, 1),
    }
}

/// The parts of `lines` by `spec`, found as `parse_directive_block` does.
fn locate_parts(lines: &[String], spec: &DirectiveSpec<'_>) -> PartRanges {
    // An empty marker line is no part of the block.
    let start = usize::from(lines.first().is_some_and(|line| line.trim().is_empty()));
    let takes_arguments = spec.arguments.takes_any();
    let takes_options = spec.takes_options();
    let argument_block_end = if takes_arguments || takes_options {
        lines[start..]
            .iter()
            .position(|line| line.trim().is_empty())
            .map_or(lines.len(), |offset| start + offset)
    } else {
        start
    };

    let (arguments_end, options, option_lines) = if takes_options {
        read_option_lines(lines, start, argument_block_end)
    } else {
        (
            argument_block_end,
            Vec::new(),
            argument_block_end..argument_block_end,
        )
    };

    let content_start = if !takes_arguments && arguments_end > start {
        // Text left in the argument block of a directive taking no argument
        // is the start of its content.
        start
    } else if option_lines.end < argument_block_end {
        // Text directly below the options, before any blank line.
        option_lines.end
    } else {
        argument_block_end
    };
    let content_start = skip_blank_lines(lines, content_start);
    let arguments = if takes_arguments {
        start..arguments_end
    } else {
        start..start
    };
    PartRanges {
        arguments,
        options,
        option_lines,
        content_start,
    }
}

/// The options in `lines[start..end]`, from its first field marker on: where
/// the arguments end, the options, and the lines they were read from.
fn read_option_lines(
    lines: &[String],
    start: usize,
    end: usize,
) -> (usize, Vec<OptionLine>, Range<usize>) {
    let Some(first) = (start..end).find(|&index| is_field_marker(&lines[index])) else {
        return (end, Vec::new(), end..end);
    };
    let (mut options, consumed) = scan_option_lines(&lines[first..end]);
    for option in &mut options {
        option.move_down(first);
    }
    (first, options, first..first + consumed)
}

/// The first line at or after `index` that is not blank.
fn skip_blank_lines(lines: &[String], index: usize) -> usize {
    lines[index.min(lines.len())..]
        .iter()
        .position(|line| !line.trim().is_empty())
        .map_or(lines.len(), |offset| index + offset)
}

/// A test's invocation of `name` with `argument` on its marker line and
/// `body_lines` below it, read by `spec` as the dispatcher would, under
/// `ctx` positioned at the marker line.
#[cfg(test)]
pub(in crate::directives) fn test_invocation<'a, 'c>(
    name: &'a str,
    spec: &DirectiveSpec<'_>,
    argument: &'a str,
    body_lines: &'a [&'a str],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'c>,
) -> DirectiveInvocation<'a, 'c> {
    let first = body_lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(body_lines.len());
    let last = body_lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(first, |index| index + 1);
    let body = DirectiveBody {
        consumed: body_lines.len(),
        lines: body_lines[first..last].to_vec(),
        first_line_offset: first,
    };
    // Leaked, since the invocation borrows its source and only a test does it.
    let marker_text: &'static str = format!(".. {name}:: {argument}")
        .trim_end()
        .to_string()
        .leak();
    let source: Vec<&'a str> = std::iter::once(marker_text)
        .chain(body_lines.iter().copied())
        .collect();
    let block = RstBlock {
        index: 0,
        span: ctx.line_span(0, marker_text),
        argument: PlacedText {
            text: argument.trim(),
            column: 0,
        },
        body: &body,
        source: DirectiveSource::new(source.leak()),
    };
    read_directive_block(name, Some(spec), &block, diagnostics, ctx)
}

/// `body` as a document writes a directive's content below its marker: after
/// a blank line, unless it opens with an option line — so a test about a
/// directive's content need not restate the blank line docutils requires
/// before it.
#[cfg(test)]
pub(in crate::directives) fn written_after_blank<'a>(body: &[&'a str]) -> Vec<&'a str> {
    let opens_with_content = body
        .iter()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| !is_field_marker(line.trim()));
    if opens_with_content && body.first().is_some_and(|line| !line.trim().is_empty()) {
        std::iter::once("").chain(body.iter().copied()).collect()
    } else {
        body.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::spec::Arguments;
    use crate::directives::spec::ContentRule;
    use rinx_ast::{DiagnosticCode, Domain, Position};

    /// A directive taking one argument keeping the rest of its line, options
    /// and content — an image with a legend, say.
    const TEXT_ARGUMENT: DirectiveSpec = DirectiveSpec {
        names: &["x"],
        doc: "A test directive.",
        arguments: Arguments::ONE_TEXT,
        content: ContentRule::Optional,
        content_hint: None,
        options: crate::directives::spec::OptionSet::NONE,
        accepts_further: true,
    };

    /// An admonition: no argument, options and content.
    const NO_ARGUMENT: DirectiveSpec = DirectiveSpec {
        arguments: Arguments::NONE,
        ..TEXT_ARGUMENT
    };

    /// What `.. x:: argument` over `body` reads as under `spec`: the
    /// arguments, option names, content lines and diagnostic codes.
    fn read(
        spec: DirectiveSpec<'static>,
        argument: &str,
        body: &[&str],
    ) -> (Vec<String>, Vec<String>, Vec<String>, Vec<DiagnosticCode>) {
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = test_invocation("x", &spec, argument, body, &mut diagnostics, &ctx);
        let options = invocation.options.iter().map(|o| o.name.clone()).collect();
        let content = invocation.content().lines;
        let codes = diagnostics.iter().map(|d| d.code).collect();
        (invocation.arguments, options, content, codes)
    }

    #[test]
    fn test_text_after_the_marker_starts_the_content_of_a_directive_taking_no_argument() {
        // Given / When — docutils' `.. note:: text`
        let (arguments, _, content, codes) = read(NO_ARGUMENT, "Mind the gap", &["   below it"]);

        // Then
        assert!(arguments.is_empty());
        assert_eq!(content, ["Mind the gap", "below it"]);
        assert!(codes.is_empty());
    }

    #[test]
    fn test_the_argument_block_ends_at_the_first_blank_line() {
        // Given / When
        let (arguments, _, content, _) =
            read(TEXT_ARGUMENT, "a long", &["   title", "", "   Content."]);

        // Then — the line below the marker continues the argument
        assert_eq!(arguments, ["a long\ntitle"]);
        assert_eq!(content, ["Content."]);
    }

    #[test]
    fn test_options_are_taken_off_the_end_of_the_argument_block() {
        // Given / When — a further signature, then options, then content
        let (arguments, options, content, _) = read(
            TEXT_ARGUMENT,
            "AF_UNIX",
            &["   AF_INET", "   :no-index:", "", "   Content."],
        );

        // Then
        assert_eq!(arguments, ["AF_UNIX\nAF_INET"]);
        assert_eq!(options, ["no-index"]);
        assert_eq!(content, ["Content."]);
    }

    #[test]
    fn test_text_directly_below_the_options_starts_the_content() {
        // Given / When — docutils refuses this as an invalid option block;
        // this build reads it as content
        let (_, options, content, codes) =
            read(TEXT_ARGUMENT, "python", &["   :linenos:", "   print(1)"]);

        // Then
        assert_eq!(options, ["linenos"]);
        assert_eq!(content, ["print(1)"]);
        assert!(codes.is_empty());
    }

    #[test]
    fn test_options_among_the_content_of_a_directive_taking_no_argument_are_blanked() {
        // Given / When — `.. note:: text` with an option below the text
        let (_, options, content, _) =
            read(NO_ARGUMENT, "Text", &["   :class: wide", "", "   More."]);

        // Then — every line keeps its index
        assert_eq!(options, ["class"]);
        assert_eq!(content, ["Text", "", "", "More."]);
    }

    #[test]
    fn test_a_role_opening_a_line_is_no_option() {
        // Given / When — the backtick makes `:pep:` a role, not a field
        let (_, options, content, _) = read(NO_ARGUMENT, "", &["   :pep:`8` matters"]);

        // Then
        assert!(options.is_empty());
        assert_eq!(content, [":pep:`8` matters"]);
    }

    #[test]
    fn test_a_missing_required_argument_is_reported() {
        // Given / When
        let (arguments, _, _, codes) = read(TEXT_ARGUMENT, "", &[]);

        // Then
        assert!(arguments.is_empty());
        assert_eq!(codes, [DiagnosticCode::DirectiveMissingArgument]);
    }

    #[test]
    fn test_surplus_words_are_reported_and_ignored_without_final_whitespace() {
        // Given
        let spec = DirectiveSpec {
            arguments: Arguments::OPTIONAL_WORD,
            ..TEXT_ARGUMENT
        };

        // When
        let (arguments, _, _, codes) = read(spec, "python extra", &[]);

        // Then
        assert_eq!(arguments, ["python"]);
        assert_eq!(codes, [DiagnosticCode::DirectiveTooManyArguments]);
    }

    #[test]
    fn test_the_last_argument_keeps_the_rest_with_final_whitespace() {
        // Given
        let spec = DirectiveSpec {
            arguments: Arguments {
                required: 1,
                optional: 1,
                final_whitespace: true,
            },
            ..TEXT_ARGUMENT
        };

        // When — a version change's version and explanation
        let (arguments, _, _, codes) = read(spec, "3.1 Some  text", &["   continued"]);

        // Then
        assert_eq!(arguments, ["3.1", "Some  text\ncontinued"]);
        assert!(codes.is_empty());
    }

    #[test]
    fn test_content_is_reported_for_a_directive_taking_none() {
        // Given
        let spec = DirectiveSpec {
            content: ContentRule::Refused,
            content_hint: Some("use figure for a caption"),
            ..TEXT_ARGUMENT
        };
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let body = ["", "   A caption."];

        // When
        test_invocation("image", &spec, "logo.png", &body, &mut diagnostics, &ctx);

        // Then
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, DiagnosticCode::DirectiveContentNotPermitted);
        assert_eq!(
            found[0].message,
            "image: takes no content; use figure for a caption"
        );
    }

    #[test]
    fn test_text_after_the_marker_is_named_when_a_directive_takes_neither() {
        // Given
        let spec = DirectiveSpec {
            arguments: Arguments::NONE,
            content: ContentRule::Refused,
            ..TEXT_ARGUMENT
        };
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        test_invocation("sectnum", &spec, "oops", &[], &mut diagnostics, &ctx);

        // Then
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(
            found[0].message,
            "sectnum: takes no argument or content, but 'oops' follows the '::'"
        );
    }

    #[test]
    fn test_a_short_multi_byte_line_does_not_panic() {
        // Given / When — a line shorter, in bytes, than the body's indent
        let (_, _, content, _) = read(NO_ARGUMENT, "", &["", "   First.", "  éfoo"]);

        // Then
        assert_eq!(content.len(), 2);
    }

    #[test]
    fn test_options_and_content_are_positioned_where_they_were_written() {
        // Given — the marker on line 1, an option on line 2, content on 4
        let input = ".. note:: Text\n   :colour: red\n\n   .. bogus::\n";

        // When
        let document = crate::parse_document("index.rst", input);

        // Then — the unknown option on its line, the unknown directive
        // on its
        let starts: Vec<Position> = document
            .diagnostics
            .iter()
            .filter_map(|d| d.span.map(|span| span.start))
            .collect();
        assert_eq!(starts, [Position::new(2, 4), Position::new(4, 4)]);
    }

    #[test]
    fn test_options_below_deeper_signatures_are_read() {
        // Given / When
        let (arguments, options, _, _) = read(
            TEXT_ARGUMENT,
            "AF_UNIX",
            &["          AF_INET", "   :no-index:", "", "   Content."],
        );

        // Then — the signature keeps its relative indentation until trimmed
        assert_eq!(arguments, ["AF_UNIX\n       AF_INET"]);
        assert_eq!(options, ["no-index"]);
    }

    #[test]
    fn test_written_after_blank_adds_the_blank_line_content_needs() {
        // Given / When / Then
        assert_eq!(written_after_blank(&["   text"]), ["", "   text"]);
        assert_eq!(written_after_blank(&["   :opt:"]), ["   :opt:"]);
        assert_eq!(written_after_blank(&["", "   text"]), ["", "   text"]);
    }

    /// The line [`DirectiveInvocation::content_span`] names for `.. x::
    /// argument` on line 1 over `body`, read under `spec`.
    fn content_line(spec: DirectiveSpec<'static>, argument: &str, body: &[&str]) -> Option<u32> {
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = test_invocation("x", &spec, argument, body, &mut diagnostics, &ctx);
        invocation.content_span().map(|span| span.start.line)
    }

    #[test]
    fn test_content_span_skips_the_blank_line_above_the_content() {
        // Given / When / Then — content on line 3
        assert_eq!(content_line(NO_ARGUMENT, "", &["", "   Content."]), Some(3));
    }

    #[test]
    fn test_content_span_skips_the_options_above_the_content() {
        // Given / When / Then — options on 2 and 3, content on 5
        assert_eq!(
            content_line(
                NO_ARGUMENT,
                "",
                &["   :class: wide", "   :name: n", "", "   Content."]
            ),
            Some(5)
        );
    }

    #[test]
    fn test_content_span_skips_an_argument_continued_below_the_marker() {
        // Given / When / Then — the argument continues on 2, content on 4
        assert_eq!(
            content_line(TEXT_ARGUMENT, "a long", &["   title", "", "   Content."]),
            Some(4)
        );
    }

    #[test]
    fn test_content_span_falls_back_to_the_marker_without_content() {
        // Given / When / Then — options only, so the marker's line 1
        assert_eq!(
            content_line(TEXT_ARGUMENT, "a", &["   :class: wide"]),
            Some(1)
        );
        assert_eq!(content_line(TEXT_ARGUMENT, "a", &[]), Some(1));
    }

    #[test]
    fn test_locate_unsplit_parts_takes_every_line_below_the_name_as_content() {
        // Given — an option line, which nothing here says is one
        let lines = |text: &[&str]| text.iter().map(ToString::to_string).collect::<Vec<_>>();

        // When
        let bare = locate_unsplit_parts(&lines(&["", "", ":a: b"]));
        let with_argument = locate_unsplit_parts(&lines(&["x y"]));

        // Then
        assert_eq!((bare.arguments, bare.content_start), (0..0, 2));
        assert!(bare.options.is_empty());
        assert_eq!(
            (with_argument.arguments, with_argument.content_start),
            (0..1, 1)
        );
    }
}
