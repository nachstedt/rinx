//! An option as a directive's reader found it, and where its parts stand.

use std::ops::Range;

use crate::context::ParseCtx;
use crate::indent::unindent_body_lines;
use rinx_ast::{EntityId, ListedId, Span, TokenKind, TokenModifiers};

/// One option as a directive's reader found it, with the source text kept so
/// a diagnostic can quote it exactly as the author wrote it.
///
/// Lines are counted, and columns within them, in the index space of the
/// directive's block (see `super::invocation`).
pub(in crate::directives) struct OptionLine {
    pub name: String,
    pub value: String,
    pub raw: String,
    /// The line the option starts on, where its name stands.
    pub line_index: usize,
    /// The columns the name takes on that line, with the punctuation that
    /// makes it one: the colons of `:name:`.
    pub name_columns: Range<usize>,
    /// The value line by line, where `value` joins them with spaces: what
    /// stands beside the name, which may be nothing, then each line the value
    /// runs on over, with its indentation.
    pub value_lines: Vec<ValueLine>,
    /// The line the option ends on, and the column behind its last character.
    pub end: (usize, usize),
}

/// One line of an option's value, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::directives) struct ValueLine {
    pub text: String,
    /// The line it is written on.
    pub line_index: usize,
    /// The column of that line `text` starts at.
    pub column: usize,
    /// Where `text` goes on elsewhere than behind its last character, in
    /// order: only YAML has such lines, whose lines it folds into one and
    /// whose escapes are longer than what they stand for.
    pub jumps: Vec<ValueJump>,
}

/// A place in a [`ValueLine`] whose text is written elsewhere from there on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) struct ValueJump {
    /// The byte of the text the new part starts at.
    pub offset: usize,
    /// The line it is written on.
    pub line_index: usize,
    /// The column of that line it starts at.
    pub column: usize,
}

impl ValueLine {
    /// The parts of the line without the blanks around it, each written in one
    /// piece: where it starts, and its text.
    pub(in crate::directives) fn trimmed_parts(&self) -> impl Iterator<Item = (ValueJump, &str)> {
        let kept_from = self.text.len() - self.text.trim_start().len();
        let kept_to = self.text.trim_end().len();
        let first = ValueJump {
            offset: 0,
            line_index: self.line_index,
            column: self.column,
        };
        let starts = std::iter::once(first).chain(self.jumps.iter().copied());
        let ends = self.jumps.iter().map(|jump| jump.offset);
        starts
            .zip(ends.chain(std::iter::once(self.text.len())))
            .filter_map(move |(start, end)| {
                let from = start.offset.max(kept_from);
                let text = self.text.get(from..end.min(kept_to))?;
                let skipped = self.text[start.offset..from].chars().count();
                let start = ValueJump {
                    offset: from,
                    column: start.column + skipped,
                    ..start
                };
                (!text.is_empty()).then_some((start, text))
            })
    }
}

impl OptionLine {
    /// Counts its lines from `lines` further up, for an option read from a part
    /// of a block.
    pub(in crate::directives) fn move_down(&mut self, lines: usize) {
        self.line_index += lines;
        self.end.0 += lines;
        for line in &mut self.value_lines {
            line.line_index += lines;
            for jump in &mut line.jumps {
                jump.line_index += lines;
            }
        }
    }

    /// The option as a whole, down to the last line of its value, for a
    /// diagnostic about it.
    pub(in crate::directives) fn span(&self, ctx: &ParseCtx<'_>) -> Option<Span> {
        let (last_line, end) = self.end;
        Some(
            ctx.position(self.line_index, self.name_columns.start)?
                .to(ctx.position(last_line, end)?),
        )
    }

    /// Exactly the characters of the option's name and its punctuation, or
    /// `None` when it was read from no source line.
    pub(in crate::directives) fn name_span(&self, ctx: &ParseCtx<'_>) -> Option<Span> {
        let Range { start, end } = self.name_columns;
        Some(
            ctx.position(self.line_index, start)?
                .to(ctx.position(self.line_index, end)?),
        )
    }

    /// Where the value starts, as a line and a column of it, when all of it
    /// stands there in one piece: only then does an offset into the value name a
    /// column.
    pub(in crate::directives) fn value_start(&self) -> Option<(usize, usize)> {
        match self.value_lines.as_slice() {
            [only] if only.jumps.is_empty() => Some((only.line_index, only.column)),
            _ => None,
        }
    }

    /// Exactly the characters of the value, beside the name or below it — `None`
    /// for an empty one, one written in several pieces, or one read from no
    /// source line.
    pub(in crate::directives) fn value_span(&self, ctx: &ParseCtx<'_>) -> Option<Span> {
        piece_span(&self.placed_characters(), ctx)
    }

    /// All that is written from the first character of the value to its last,
    /// with any escape between them — `None` for an empty value, or one read from
    /// no source line.
    pub(in crate::directives) fn written_span(&self, ctx: &ParseCtx<'_>) -> Option<Span> {
        let characters = self.placed_characters();
        let (first_line, start) = characters.first()?.1?;
        let (last_line, last) = characters.last()?.1?;
        Some(
            ctx.position(first_line, start)?
                .to(ctx.position(last_line, last + 1)?),
        )
    }

    /// The ids the value lists between commas, each with exactly its characters
    /// where they are written in one piece. What is no id is left out.
    pub(in crate::directives) fn listed_ids(&self, ctx: &ParseCtx<'_>) -> Vec<ListedId> {
        let characters = self.placed_characters();
        let listed = characters.split(|(c, _)| *c == ',').filter_map(|item| {
            let is_blank = |(c, _): &&PlacedCharacter| c.is_whitespace();
            let leading = item.iter().take_while(is_blank).count();
            let item = &item[leading..];
            let trailing = item.iter().rev().take_while(is_blank).count();
            let item = &item[..item.len() - trailing];
            let written: String = item.iter().map(|(c, _)| c).collect();
            Some(ListedId {
                id: EntityId::new(&written).ok()?,
                span: piece_span(item, ctx),
            })
        });
        listed.collect()
    }

    /// The characters of the value, a space between those of two lines.
    fn placed_characters(&self) -> Vec<PlacedCharacter> {
        let mut placed = Vec::new();
        for line in &self.value_lines {
            if !placed.is_empty() && !line.text.trim().is_empty() {
                placed.push((' ', None));
            }
            for (start, part) in line.trimmed_parts() {
                let columns = start.column..;
                let part = part.chars().zip(columns);
                placed.extend(part.map(|(c, column)| (c, Some((start.line_index, column)))));
            }
        }
        placed
    }

    /// The value with its line breaks, as docutils hands it to a directive:
    /// the lines below the name lose their common indentation, and nothing
    /// written beside the name is no line.
    pub(in crate::directives) fn multiline_value(&self) -> String {
        let lines: Vec<&str> = self
            .value_lines
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        join_value_lines(&lines)
    }

    /// [`Self::multiline_value`] with the tabs the value was written with.
    pub(in crate::directives) fn multiline_value_with_tabs(&self, ctx: &ParseCtx<'_>) -> String {
        let lines: Vec<String> = self
            .value_lines
            .iter()
            .map(|line| ctx.text_with_tabs(line.line_index, line.column, &line.text))
            .collect();
        join_value_lines(&lines.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

/// A character of a value, and the line and column it is written at, if it is.
type PlacedCharacter = (char, Option<(usize, usize)>);

/// The place of `characters` when they stand one behind the other.
fn piece_span(characters: &[PlacedCharacter], ctx: &ParseCtx<'_>) -> Option<Span> {
    let (line, start) = characters.first()?.1?;
    let mut places = characters.iter().zip(start..);
    places
        .all(|((_, place), column)| *place == Some((line, column)))
        .then_some(())?;
    Some(
        ctx.position(line, start)?
            .to(ctx.position(line, start + characters.len())?),
    )
}

/// `lines` of an option's value, the first standing beside its name, joined
/// by line breaks as [`OptionLine::multiline_value`] says.
fn join_value_lines(lines: &[&str]) -> String {
    let Some((beside, below)) = lines.split_first() else {
        return String::new();
    };
    std::iter::once(*beside)
        .filter(|beside| !beside.is_empty())
        .chain(unindent_body_lines(below))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Records the name of each of `options` for an editor colouring it — see
/// [`rinx_ast::SyntaxTable`].
pub(in crate::directives) fn record_option_names(options: &[OptionLine], ctx: &ParseCtx<'_>) {
    for option in options {
        ctx.record_token(
            TokenKind::Option,
            TokenModifiers::NONE,
            option.name_span(ctx),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::rst_block::scan_option_lines;
    use rinx_ast::Domain;

    fn lines(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn test_move_down_moves_the_name_and_every_line_of_the_value() {
        // Given
        let (mut options, _) = scan_option_lines(&lines(&[":a: one", "  two"]));

        // When
        options[0].move_down(3);

        // Then
        assert_eq!(options[0].line_index, 3);
        let indices: Vec<_> = options[0]
            .value_lines
            .iter()
            .map(|l| l.line_index)
            .collect();
        assert_eq!(indices, [3, 4]);
    }

    #[test]
    fn test_an_option_is_placed_where_its_reader_found_it() {
        // Given — `name: value`, its value a line below, as no `:name:` is
        let option = OptionLine {
            name: "name".to_string(),
            value: "x".to_string(),
            raw: "name:".to_string(),
            line_index: 0,
            name_columns: 0..5,
            value_lines: vec![ValueLine {
                text: "x".to_string(),
                line_index: 1,
                column: 2,
                jumps: Vec::new(),
            }],
            end: (1, 3),
        };
        let ctx = ParseCtx::with_domain(Domain::Py);
        let span = |line, start, end| {
            Some(Span::new(
                rinx_ast::Position::new(line, start),
                rinx_ast::Position::new(line, end),
            ))
        };

        // When / Then
        assert_eq!(option.name_span(&ctx), span(1, 1, 6));
        assert_eq!(option.value_span(&ctx), span(2, 3, 4));
        assert_eq!(
            option.span(&ctx).map(|span| (span.start, span.end)),
            Some((rinx_ast::Position::new(1, 1), rinx_ast::Position::new(2, 4)))
        );
    }

    #[test]
    fn test_trimmed_parts_leave_out_the_blanks_around_the_line() {
        // Given " ab c ", its second word written on the line below
        let at = |offset, line_index, column| ValueJump {
            offset,
            line_index,
            column,
        };
        let line = ValueLine {
            text: " ab c ".to_string(),
            line_index: 0,
            column: 4,
            jumps: vec![at(4, 1, 2), at(5, 1, 9)],
        };

        // When
        let parts: Vec<_> = line.trimmed_parts().collect();

        // Then
        assert_eq!(parts, [(at(1, 0, 5), "ab "), (at(4, 1, 2), "c")]);
    }

    #[test]
    fn test_multiline_value_with_tabs_restores_the_tabs_of_every_line() {
        // Given
        let written = ":header:\ta\tb\n   c\td";
        let expansion =
            crate::tab_expansion::expand_tabs(written, crate::tab_expansion::TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns);
        let expanded: Vec<String> = expansion.text.lines().map(String::from).collect();
        let (options, _) = scan_option_lines(&expanded);

        // When / Then
        assert_eq!(options[0].multiline_value_with_tabs(&ctx), "a\tb\nc\td");
    }

    /// The span `value_span` gives the first option of `body`, read with
    /// no origin to rebase onto.
    fn first_value_span(body: &[&str]) -> Option<Span> {
        let (options, _) = scan_option_lines(&lines(body));
        options[0].value_span(&ParseCtx::with_domain(Domain::Py))
    }

    #[test]
    fn test_value_span_is_the_value_alone() {
        // When — `install` past `:name:` and two blanks
        let span = first_value_span(&[":name:  install"]);

        // Then
        assert_eq!(
            span,
            Some(Span::new(
                rinx_ast::Position::new(1, 9),
                rinx_ast::Position::new(1, 16)
            ))
        );
    }

    #[test]
    fn test_value_span_is_none_for_an_empty_or_continued_value() {
        // When / Then
        assert_eq!(first_value_span(&[":name:"]), None);
        assert_eq!(first_value_span(&[":name: first", "   second"]), None);
    }

    #[test]
    fn test_value_span_finds_a_value_below_the_name() {
        // When / Then
        assert_eq!(
            first_value_span(&[":name:", "   install"]),
            Some(Span::new(
                rinx_ast::Position::new(2, 4),
                rinx_ast::Position::new(2, 11)
            ))
        );
    }

    #[test]
    fn test_written_span_goes_over_the_escapes_of_a_value() {
        // Given `R\x5f1` behind `:id: `
        let (mut options, _) = scan_option_lines(&lines(&[":id: R_1", ":id:"]));
        options[0].value_lines[0].jumps = vec![ValueJump {
            offset: 2,
            line_index: 0,
            column: 10,
        }];
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        assert_eq!(options[0].value_span(&ctx), None);
        assert_eq!(
            options[0].written_span(&ctx),
            Some(Span::new(
                rinx_ast::Position::new(1, 6),
                rinx_ast::Position::new(1, 12)
            ))
        );
        assert_eq!(options[1].written_span(&ctx), None);
    }

    #[test]
    fn test_listed_ids_are_placed_on_every_line_of_the_value() {
        // Given
        let (mut options, _) = scan_option_lines(&lines(&[":links: A_1 ,, b c,", "   B_2"]));
        // `C_3`, its last character written by a longer escape
        options[0].value_lines.push(ValueLine {
            text: ", C_3 ,D_4".to_string(),
            line_index: 2,
            column: 0,
            jumps: vec![ValueJump {
                offset: 4,
                line_index: 2,
                column: 7,
            }],
        });

        // When
        let listed = options[0].listed_ids(&ParseCtx::with_domain(Domain::Py));

        // Then
        let found: Vec<_> = listed
            .iter()
            .map(|listed| {
                let start = listed.span.map(|span| (span.start.line, span.start.column));
                (listed.id.as_str(), start)
            })
            .collect();
        assert_eq!(
            found,
            [
                ("A_1", Some((1, 9))),
                ("B_2", Some((2, 4))),
                ("C_3", None),
                ("D_4", Some((3, 11))),
            ]
        );
    }

    /// The span `name_span` gives the first option of `body`.
    fn first_name_span(body: &[&str]) -> Option<Span> {
        let (options, _) = scan_option_lines(&lines(body));
        options[0].name_span(&ParseCtx::with_domain(Domain::Py))
    }

    #[test]
    fn test_name_span_is_the_name_and_its_colons() {
        // When
        let span = first_name_span(&[":name:  install"]);

        // Then
        assert_eq!(
            span,
            Some(Span::new(
                rinx_ast::Position::new(1, 1),
                rinx_ast::Position::new(1, 7)
            ))
        );
    }

    #[test]
    fn test_name_span_stops_at_the_line_end_without_a_closing_colon() {
        // When
        let span = first_name_span(&[":oops"]);

        // Then
        assert_eq!(span.map(|span| span.end.column), Some(6));
    }

    #[test]
    fn test_multiline_value_keeps_line_breaks_and_relative_indentation() {
        for (written, expected) in [
            (vec![":alt: one"], "one"),
            (vec![":alt:"], ""),
            (
                vec![":alt: one", "   two", "     three"],
                "one\ntwo\n  three",
            ),
            (vec![":alt:", "     one", "   two"], "  one\ntwo"),
        ] {
            // Given
            let (options, _) = scan_option_lines(&lines(&written));

            // When / Then
            assert_eq!(options[0].multiline_value(), expected);
        }
    }

    #[test]
    fn test_span_ends_with_the_last_line_of_the_value() {
        for (written, end) in [
            (&[":alt: one"][..], (1, 10)),
            (&[":alt:"], (1, 6)),
            (&[":oops"], (1, 6)),
            (&[":alt: one", "   two", "     three"], (3, 11)),
            (&[":alt:", "   two"], (2, 7)),
        ] {
            // Given
            let (options, _) = scan_option_lines(&lines(written));

            // When
            let span = options[0].span(&ParseCtx::with_domain(Domain::Py));

            // Then
            let expected = Span::new(
                rinx_ast::Position::new(1, 1),
                rinx_ast::Position::new(end.0, end.1),
            );
            assert_eq!(span, Some(expected), "{written:?}");
        }
    }
}
