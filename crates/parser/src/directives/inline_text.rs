//! The parts of a directive that are text with inline markup — a title given as
//! its argument, a `:caption:`, a button's label — read with every construct
//! in them sited where it was written.

use rinx_ast::InlineNode;

use crate::context::ParseCtx;
use crate::inline::{SourceMap, parse_inline_text_mapped, parse_titling_inline_text};

use super::invocation::DirectiveInvocation;
use super::options::{OptionLine, ValueLine};
use super::placed_text::PlacedText;

/// Parses `lines` as one text with inline markup, or `None` when they hold
/// nothing but blanks.
///
/// Each line comes with its index in the space `ctx` positions, and
/// [`PlacedText::column`] is the column its text starts at. The lines are
/// joined by the newlines docutils' `inline_text` receives them with, without
/// the blanks around each.
pub(in crate::directives) fn parse_inline_lines<'t>(
    lines: impl IntoIterator<Item = (usize, PlacedText<'t>)>,
    ctx: &ParseCtx<'_>,
) -> Option<Vec<InlineNode>> {
    let (text, map) = joined_lines(lines)?;
    Some(parse_inline_text_mapped(
        &text,
        ctx.default_domain,
        &map,
        ctx,
    ))
}

/// `lines` joined as [`parse_inline_lines`] parses them, with where each was
/// written, or `None` when they hold nothing but blanks.
fn joined_lines<'t>(
    lines: impl IntoIterator<Item = (usize, PlacedText<'t>)>,
) -> Option<(String, SourceMap)> {
    let mut text = String::new();
    let mut map = SourceMap::none();
    for (index, line) in lines {
        let written = line.trim_start();
        let written_text = written.text.trim_end();
        if written_text.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        map.push(text.len(), written_text, index, written.column);
        text.push_str(written_text);
    }
    (!text.is_empty()).then_some((text, map))
}

/// Parses the whole argument of `invocation` as inline markup — the title of
/// an admonition, a table or a dropdown — or `None` when none was written.
pub(in crate::directives) fn parse_title_argument(
    invocation: &DirectiveInvocation<'_, '_>,
) -> Option<Vec<InlineNode>> {
    parse_inline_lines(argument_lines(invocation), &invocation.ctx)
}

/// [`parse_title_argument`] for a title its block's id is made of, also
/// returning what it is called where its text does not say it (see
/// [`rinx_ast::written_name`]).
pub(in crate::directives) fn parse_naming_title_argument(
    invocation: &DirectiveInvocation<'_, '_>,
) -> Option<(Vec<InlineNode>, Option<String>)> {
    let ctx = &invocation.ctx;
    let (text, map) = joined_lines(argument_lines(invocation))?;
    Some(parse_titling_inline_text(
        &text,
        ctx.default_domain,
        &map,
        ctx,
    ))
}

/// The lines of the argument of `invocation`, each with its index.
fn argument_lines<'i>(
    invocation: &'i DirectiveInvocation<'_, '_>,
) -> impl Iterator<Item = (usize, PlacedText<'i>)> {
    invocation.argument_lines.clone().map(|index| {
        let text = invocation.lines[index].as_str();
        (index, PlacedText { text, column: 0 })
    })
}

/// Parses the value of an option — a `:caption:` — as inline markup, or
/// `None` when it is empty.
pub(in crate::directives) fn parse_option_text(
    option: &OptionLine,
    ctx: &ParseCtx<'_>,
) -> Option<Vec<InlineNode>> {
    let (text, map) = joined_value(&option.value_lines)?;
    Some(parse_inline_text_mapped(
        &text,
        ctx.default_domain,
        &map,
        ctx,
    ))
}

/// `lines` of an option's value joined as [`joined_lines`] joins those of an
/// argument, whose lines are never written in several pieces.
fn joined_value(lines: &[ValueLine]) -> Option<(String, SourceMap)> {
    let mut text = String::new();
    let mut map = SourceMap::none();
    for line in lines.iter().filter(|line| !line.text.trim().is_empty()) {
        if !text.is_empty() {
            text.push('\n');
        }
        for (start, part) in line.trimmed_parts() {
            map.push(text.len(), part, start.line_index, start.column);
            text.push_str(part);
        }
    }
    (!text.is_empty()).then_some((text, map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Diagnostics;
    use crate::directives::options::ValueJump;
    use crate::directives::rst_block::scan_option_lines;
    use crate::directives::rst_block::test_invocation;
    use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec, OptionSet};
    use rinx_ast::Position;

    /// A directive taking a title and content.
    const TITLED: DirectiveSpec = DirectiveSpec {
        names: &["x"],
        doc: "A test directive.",
        arguments: Arguments::OPTIONAL_TEXT,
        content: ContentRule::Optional,
        content_hint: None,
        options: OptionSet::NONE,
        accepts_further: true,
    };

    /// `text` as a line starting at column 0.
    const fn line(text: &str) -> PlacedText<'_> {
        PlacedText { text, column: 0 }
    }

    /// The start of the first node with a span.
    fn first_start(inlines: &[InlineNode]) -> Option<Position> {
        inlines
            .iter()
            .find_map(|inline| inline.span().map(|span| span.start))
    }

    /// The title of an `x` directive with `argument` and `body`.
    fn title_of(argument: &str, body: &[&str]) -> Option<Vec<InlineNode>> {
        let ctx = ParseCtx::default();
        let mut diagnostics = Diagnostics::default();
        let invocation = test_invocation("x", &TITLED, argument, body, &mut diagnostics, &ctx);
        parse_title_argument(&invocation)
    }

    /// The text of the first option of `block`.
    fn option_text_of(block: &[&str]) -> Option<Vec<InlineNode>> {
        let lines: Vec<String> = block.iter().map(ToString::to_string).collect();
        let (options, _) = scan_option_lines(&lines);
        parse_option_text(&options[0], &ParseCtx::default())
    }

    #[test]
    fn test_joined_value_knows_where_each_piece_is_written() {
        // Given a line in two pieces, a blank one and one more
        let value_line = |text: &str, line_index, jumps| ValueLine {
            text: text.to_string(),
            line_index,
            column: 3,
            jumps,
        };
        let jump = ValueJump {
            offset: 2,
            line_index: 1,
            column: 7,
        };
        let lines = [
            value_line("a *b*", 0, vec![jump]),
            value_line(" ", 2, Vec::new()),
            value_line(" *c*", 3, Vec::new()),
        ];

        // When
        let (text, map) = joined_value(&lines).expect("a value");

        // Then
        assert_eq!(text, "a *b*\n*c*");
        let ctx = ParseCtx::default();
        let at = |offset| map.position(offset, &ctx).map(|point| point.position);
        assert_eq!(at(2), Some(Position::new(2, 8)));
        assert_eq!(at(6), Some(Position::new(4, 5)));
        assert!(joined_value(&lines[1..2]).is_none());
    }

    #[test]
    fn test_parse_inline_lines_reads_markup_running_over_two_lines() {
        // Given
        let lines = [(0, line("one *two")), (1, line("")), (2, line("  three*"))];

        // When
        let inlines = parse_inline_lines(lines, &ParseCtx::default());

        // Then
        assert_eq!(
            inlines,
            Some(vec![
                InlineNode::Text("one ".to_string()),
                InlineNode::Emphasis(vec![InlineNode::Text("two\nthree".to_string())]),
            ])
        );
    }

    #[test]
    fn test_parse_inline_lines_sites_a_role_on_its_own_line() {
        // Given
        let lines = [(0, line("one")), (3, line("  é :ref:`two`"))];

        // When
        let inlines = parse_inline_lines(lines, &ParseCtx::default()).unwrap();

        // Then — counted in characters, past the indentation
        let start = first_start(&inlines).unwrap();
        assert_eq!((start.line, start.column), (4, 5));
    }

    #[test]
    fn test_parse_inline_lines_of_blanks_is_no_text() {
        // Given / When / Then
        assert_eq!(
            parse_inline_lines([(0, line("  "))], &ParseCtx::default()),
            None
        );
    }

    #[test]
    fn test_parse_title_argument_reads_the_whole_argument() {
        // Given / When
        let title = title_of("A *wrapped", &["   title*", "", "   Body."]);

        // Then
        assert_eq!(
            title,
            Some(vec![
                InlineNode::Text("A ".to_string()),
                InlineNode::Emphasis(vec![InlineNode::Text("wrapped\ntitle".to_string())]),
            ])
        );
    }

    #[test]
    fn test_parse_title_argument_without_one_is_none() {
        // Given / When / Then
        assert_eq!(title_of("", &["", "   Body."]), None);
    }

    #[test]
    fn test_parse_option_text_sites_a_role_beside_the_name_and_below_it() {
        // Given / When
        let beside = option_text_of(&[":caption:  See :ref:`x`"]).unwrap();
        let below = option_text_of(&[":caption: See", "   the :ref:`x`"]).unwrap();

        // Then
        let [beside, below] = [&beside, &below].map(|text| first_start(text).unwrap());
        assert_eq!((beside.line, beside.column), (1, 16));
        assert_eq!((below.line, below.column), (2, 8));
    }

    #[test]
    fn test_parse_option_text_of_an_empty_value_is_none() {
        // Given / When / Then
        assert_eq!(option_text_of(&[":caption:"]), None);
    }
}
