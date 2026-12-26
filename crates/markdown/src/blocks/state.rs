//! What the block rules share while one text is read (markdown-it's
//! `StateBlock`).

use std::cell::OnceCell;
use std::collections::BTreeMap;

use super::amsmath;
use super::line_marks::LineMarks;
use super::math_block;
use super::quoted_lines::{Layers, Surroundings};
use super::rule::{Interrupted, Rule};
use crate::characters::{is_space, tab_width};
use crate::definitions::LinkDefinition;
use crate::options::{Feature, Options, SubstitutionDelimiters, Syntax};
use crate::text::{Slice, Text, TextLine, ZeroBasedSpan};

/// The state of reading one text.
#[derive(Debug)]
pub(super) struct State<'a> {
    /// The text.
    pub(super) source: &'a str,
    /// Where each line of it starts, whatever quotes surround it.
    line_starts: Vec<usize>,
    /// The lines as the block being read sees them.
    pub(super) layers: Layers,
    /// The first line not read yet.
    pub(super) line: usize,
    /// The line before which paragraphs end, even one going on below the
    /// block around it (`lineMax`).
    pub(super) line_end: usize,
    /// The indentation that belongs to the blocks around the one being read
    /// (`blkIndent`).
    pub(super) block_indent: usize,
    /// The indentation outside the innermost list item (`listIndent`).
    pub(super) list_indent: Option<usize>,
    /// Whether a definition of a term stands around what is read (`ddIndent`).
    pub(super) in_definition: bool,
    /// How many quotes, list items and footnotes may still nest here.
    pub(super) nesting_left: usize,
    /// What is read.
    pub(super) syntax: Syntax,
    pub(super) substitution: SubstitutionDelimiters,
    /// The rules of the syntax being read, in the order they are tried.
    pub(super) rules: Vec<Rule>,
    /// The link definitions read so far.
    pub(super) definitions: Vec<LinkDefinition>,
    /// The destinations of what would be one if a link might lead there.
    pub(super) refused_destinations: Vec<ZeroBasedSpan>,
    /// The lines that may end a block of math, found when one is looked for.
    math_endings: OnceCell<Vec<usize>>,
    /// The lines that end an environment of LaTeX, by its name, found when one
    /// is looked for.
    environment_endings: OnceCell<BTreeMap<&'a str, Vec<usize>>>,
}

impl<'a> State<'a> {
    /// The state before the first line of `source`.
    pub(super) fn new(source: &'a str, options: &Options) -> Self {
        let mut line_starts = Vec::new();
        let mut lines = Vec::new();
        let mut begin = 0;
        for line in source.split_inclusive('\n') {
            let end = begin + line.trim_end_matches('\n').len();
            let marks = LineMarks::new(source, begin, end);
            // As in markdown-it, spaces after the last line ending are no line.
            if !(marks.is_blank() && end == source.len()) {
                line_starts.push(begin);
                lines.push(marks);
            }
            begin += line.len();
        }
        let layers = Layers::new(lines, source.len());
        Self {
            source,
            line_starts,
            line: 0,
            line_end: layers.count(),
            layers,
            block_indent: 0,
            list_indent: None,
            in_definition: false,
            nesting_left: options.nesting_left,
            syntax: options.syntax,
            substitution: options.substitution,
            rules: Rule::all_in(options.syntax),
            definitions: Vec::new(),
            refused_destinations: Vec::new(),
            math_endings: OnceCell::new(),
            environment_endings: OnceCell::new(),
        }
    }

    /// `line` as the block being read sees it.
    pub(super) fn marks(&self, line: usize) -> LineMarks {
        self.layers.get(line)
    }

    /// Whether `line` is blank.
    pub(super) fn is_blank(&self, line: usize) -> bool {
        self.marks(line).is_blank()
    }

    /// The first line from `line` on that is not blank.
    pub(super) fn skip_blank_lines(&self, line: usize) -> usize {
        (line..self.line_end)
            .find(|&line| !self.is_blank(line))
            .unwrap_or_else(|| line.max(self.line_end))
    }

    /// Whether `line` is indented less than the blocks around it require, so
    /// that it stands outside them.
    pub(super) fn is_outdented(&self, line: usize) -> bool {
        self.marks(line).indent < Some(self.block_indent)
    }

    /// Whether `line` is indented so far that it is code, if there is any
    /// (`is_code_block`).
    pub(super) fn is_code(&self, line: usize) -> bool {
        self.syntax.has(Feature::IndentedCode) && self.is_far_indented(line)
    }

    /// Whether `line` is indented as far as code is.
    fn is_far_indented(&self, line: usize) -> bool {
        self.marks(line).indent >= Some(self.block_indent + 4)
    }

    /// Whether `line` goes on with the paragraph above it, whatever is
    /// written on it. That does not depend on whether there is code.
    pub(super) fn is_lazy(&self, line: usize) -> bool {
        self.is_far_indented(line) || self.marks(line).indent.is_none()
    }

    /// Whether `line` goes on with the link definition above it, whatever is
    /// written on it.
    pub(super) fn continues_definition(&self, line: usize) -> bool {
        self.is_code(line) || self.marks(line).indent.is_none()
    }

    /// What stands on `line` after its indentation.
    pub(super) fn content(&self, line: usize) -> &'a str {
        let marks = self.marks(line);
        &self.source[marks.content..marks.end]
    }

    /// The first byte of [`content`](Self::content), unless `line` is blank.
    pub(super) fn first_byte(&self, line: usize) -> Option<u8> {
        self.content(line).bytes().next()
    }

    /// Whether a block starting on `line` ends `interrupted`.
    pub(super) fn ends(&self, interrupted: Interrupted, line: usize) -> bool {
        let Some(first) = self.first_byte(line) else {
            return false;
        };
        self.rules.iter().any(|rule| {
            rule.can_start_with(first)
                && rule.can_end(interrupted)
                && rule.starts(self, line, interrupted)
        })
    }

    /// The first line behind `line` and before `end` that may end a block of
    /// math.
    pub(super) fn math_ending_below(&self, line: usize, end: usize) -> Option<usize> {
        // Without this list, many `$$` that nothing ends would each search all
        // that is behind them.
        let endings = self.math_endings.get_or_init(|| self.math_endings());
        let next = endings.partition_point(|&ending| ending <= line);
        endings.get(next).copied().filter(|&ending| ending < end)
    }

    /// The lines that may end a block of math, in the order written. They are
    /// looked at whole: only the first line of a block may have more before it
    /// than `>` and indentation, and that does not end math started above it.
    fn math_endings(&self) -> Vec<usize> {
        let lines = self.line_starts.iter().enumerate();
        let ending = lines.filter(|&(line, &start)| {
            let written = &self.source[start..self.marks(line).end];
            math_block::ending(written, self.syntax).is_some()
        });
        ending.map(|(line, _)| line).collect()
    }

    /// The first line from `line` on and before `end` that ends an environment
    /// called `name`.
    pub(super) fn environment_ending(&self, name: &str, line: usize, end: usize) -> Option<usize> {
        // As for `math_endings`.
        let endings = self
            .environment_endings
            .get_or_init(|| self.environment_endings());
        let endings = endings.get(name)?;
        let next = endings.partition_point(|&ending| ending < line);
        endings.get(next).copied().filter(|&ending| ending < end)
    }

    /// The lines that end an environment, by its name, in the order written.
    /// They are looked at whole: no `>` or marker of a list is in the closing.
    fn environment_endings(&self) -> BTreeMap<&'a str, Vec<usize>> {
        let mut endings: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (line, &start) in self.line_starts.iter().enumerate() {
            if let Some(name) = amsmath::closed(&self.source[start..self.marks(line).end]) {
                endings.entry(name).or_default().push(line);
            }
        }
        endings
    }

    /// What decides which lines a quote ending before `end` finds here.
    pub(super) const fn surroundings(&self, end: usize) -> Surroundings {
        Surroundings {
            block_indent: self.block_indent,
            list_indent: self.list_indent,
            in_definition: self.in_definition,
            end,
        }
    }

    /// How many characters stand before byte `at` on `line`.
    pub(super) fn column(&self, line: usize, at: usize) -> usize {
        self.source[self.line_starts[line]..at].chars().count()
    }

    /// The source between bytes `from` and `to`, both on `line`.
    pub(super) fn slice(&self, line: usize, from: usize, to: usize) -> Slice<'a> {
        Slice {
            line,
            column: self.column(line, from),
            text: &self.source[from..to],
        }
    }

    /// `line` without its first `indent` columns, as far as they are
    /// indentation or the marker of a list item.
    pub(super) fn unindented(&self, line: usize, indent: usize) -> TextLine<'a> {
        let marks = self.marks(line);
        let mut column = 0;
        let mut at = marks.begin;
        for (offset, character) in self.source[marks.begin..marks.end].char_indices() {
            if column >= indent {
                break;
            }
            let from = marks.begin + offset;
            column += match character {
                '\t' => tab_width(column + marks.base),
                ' ' => 1,
                _ if from < marks.content => 1,
                _ => break,
            };
            at = from + character.len_utf8();
        }
        TextLine {
            padding: column.saturating_sub(indent),
            slice: self.slice(line, at, marks.end),
        }
    }

    /// The lines from `start` up to `end`, each without its first `indent`
    /// columns (`getLines`).
    pub(super) fn unindented_lines(
        &self,
        start: usize,
        end: usize,
        indent: usize,
    ) -> Vec<TextLine<'a>> {
        (start..end)
            .map(|line| self.unindented(line, indent))
            .collect()
    }

    /// The text of the blocks around the one being read, from line `start` up
    /// to `end`.
    pub(super) fn text(&self, start: usize, end: usize) -> Text<'a> {
        Text::new(self.unindented_lines(start, end, self.block_indent))
    }

    /// The same without the whitespace around it, as a paragraph holds it.
    pub(super) fn trimmed_text(&self, start: usize, end: usize) -> Text<'a> {
        Text::trimmed(self.unindented_lines(start, end, self.block_indent))
    }
}

/// Where `text` ends without the spaces and tabs at its end, and where the run
/// of the character `byte` before that starts (`skipSpacesBack`,
/// `skipCharsStrBack`).
pub(super) fn trailing_run(text: &str, byte: u8) -> (usize, usize) {
    let bytes = text.as_bytes();
    let spaces = bytes.iter().rev().take_while(|&&at| is_space(at)).count();
    let end = bytes.len() - spaces;
    let run = bytes[..end].iter().rev().take_while(|&&at| at == byte);
    (end, end - run.count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{slice, state};

    #[test]
    fn test_new_state_has_no_line_for_trailing_spaces() {
        // Given / When / Then
        assert_eq!(state("a\n\nb\n").line_end, 3);
        assert_eq!(state("a\n  ").line_end, 1);
        assert_eq!(state("a\n  \n").line_end, 2);
        assert_eq!(state("").line_end, 0);
    }

    #[test]
    fn test_skip_blank_lines_ends_with_the_text() {
        // Given
        let state = state("a\n\n \nb\n\n");

        // When
        let found = [0, 1, 3, 4, 9].map(|line| state.skip_blank_lines(line));

        // Then
        assert_eq!(found, [0, 3, 3, 5, 9]);
        assert!(state.is_blank(2) && !state.is_blank(3));
    }

    #[test]
    fn test_indentation_is_seen_from_the_block_around_the_line() {
        // Given
        let mut state = state(" a\n     b\n      c\nd");
        state.block_indent = 2;
        let lazy = LineMarks {
            indent: None,
            ..state.marks(3)
        };
        state.layers.replace(3, lazy);

        // When
        let outdented = [0, 1, 2, 3].map(|line| state.is_outdented(line));
        let code = [0, 1, 2, 3].map(|line| state.is_code(line));
        let lazy = [0, 1, 2, 3].map(|line| state.is_lazy(line));

        // Then
        assert_eq!(outdented, [true, false, false, true]);
        assert_eq!(code, [false, false, true, false]);
        assert_eq!(lazy, [false, false, true, true]);
    }

    #[test]
    fn test_indentation_makes_no_code_that_is_not_read() {
        // Given
        let options = Options {
            syntax: Syntax::MYST.without(Feature::IndentedCode),
            ..Options::myst(1)
        };

        // When
        let state = State::new("a\n    b", &options);

        // Then
        assert!(!state.is_code(1) && state.is_lazy(1));
        assert!(!state.continues_definition(1));
    }

    #[test]
    fn test_content_starts_after_the_indentation() {
        // Given
        let state = state("  é a \n\t");

        // When / Then
        assert_eq!(state.content(0), "é a ");
        assert_eq!(state.first_byte(0), Some(0xc3));
        assert_eq!(state.first_byte(1), None);
    }

    #[test]
    fn test_ends_asks_the_rules_that_may() {
        // Given
        let state = state("# a");

        // When / Then
        assert!(state.ends(Interrupted::Paragraph, 0));
        assert!(!state.ends(Interrupted::List, 0));
    }

    #[test]
    fn test_surroundings_are_those_of_the_state() {
        // Given
        let mut state = state("a");
        state.block_indent = 4;
        state.list_indent = Some(2);

        // When
        let surroundings = state.surroundings(7);

        // Then
        assert_eq!(
            surroundings,
            Surroundings {
                block_indent: 4,
                list_indent: Some(2),
                in_definition: false,
                end: 7
            }
        );
    }

    #[test]
    fn test_slice_counts_its_column_in_characters() {
        // Given
        let state = state("a\néö b");

        // When
        let found = state.slice(1, 6, 8);

        // Then
        assert_eq!(found, slice(1, 2, " b"));
        assert_eq!(state.column(1, 7), 3);
    }

    #[test]
    fn test_unindented_takes_off_as_much_as_there_is() {
        // Given
        let state = state("   a\n\tb\nc");

        // When
        let lines = state.unindented_lines(0, 3, 2);

        // Then
        assert_eq!(
            lines,
            [
                slice(0, 2, " a").into(),
                TextLine {
                    padding: 2,
                    slice: slice(1, 1, "b"),
                },
                slice(2, 0, "c").into(),
            ]
        );
        assert_eq!(state.unindented(0, 0), slice(0, 0, "   a").into());
    }

    #[test]
    fn test_unindented_takes_off_the_marker_of_an_item() {
        // Given
        let mut state = state("- a");
        let inside = LineMarks {
            content: 2,
            ..state.marks(0)
        };
        state.layers.replace(0, inside);

        // When
        let line = state.unindented(0, 2);

        // Then
        assert_eq!(line, slice(0, 2, "a").into());
    }

    #[test]
    fn test_text_is_that_of_the_block_around() {
        // Given
        let mut state = state("   a\n    b  ");
        state.block_indent = 2;

        // When / Then
        assert_eq!(state.text(0, 2).joined(), " a\n  b  ");
        assert_eq!(state.trimmed_text(0, 2).joined(), "a\n  b");
    }

    #[test]
    fn test_trailing_run_stands_before_the_spaces() {
        // Given / When / Then
        assert_eq!(trailing_run("a ## ", b'#'), (4, 2));
        assert_eq!(trailing_run("a ", b'#'), (1, 1));
        assert_eq!(trailing_run("", b'#'), (0, 0));
    }
}
