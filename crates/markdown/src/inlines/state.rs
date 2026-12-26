//! The text being read and the tokens read from it (markdown-it's
//! `StateInline`).

use std::ops::Range;

use super::backticks::BacktickRuns;
use super::footnote_ref::NextStop;
use super::html_inline::LastEnds;
use super::link::{Opener, Target};
use crate::definitions::LinkDefinitions;
use crate::inline_tree::AutolinkKind;
use crate::options::Syntax;

/// A piece of the text, before the tree is made.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Token {
    /// Its bytes in the text.
    pub(super) range: Range<usize>,
    pub(super) kind: TokenKind,
}

/// The kinds of tokens.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TokenKind {
    /// Text that stands for itself.
    Text,
    /// `[`, `![` or `]`. Text, unless a link makes it an [`Open`](Self::Open)
    /// or [`Close`](Self::Close).
    Bracket,
    /// A punctuation character behind a backslash.
    Escaped(char),
    /// An entity, and what it stands for.
    Entity(String),
    /// Code between runs of this many backticks.
    Code(usize),
    /// Math between this many `$`.
    Math(usize),
    /// A role whose name has `name` bytes, and whose content stands between runs
    /// of `marker` backticks.
    Role { name: usize, marker: usize },
    /// `[^label]`.
    FootnoteReference,
    /// An address between angle brackets.
    Autolink(AutolinkKind),
    /// Raw HTML.
    Html,
    /// A line ending with the spaces around it.
    SoftBreak,
    /// The same, for a hard line break.
    HardBreak,
    /// A run of `*`, `_` or `~`.
    Delimiters,
    /// The start of a link or image, up to the text in it.
    Open(LinkKind, Box<Target>),
    /// The end of a link or image, from the text in it on.
    Close,
}

/// What brackets make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LinkKind {
    Link,
    Image,
}

/// The text being read.
pub(super) struct State<'t> {
    /// The text of the block, its lines joined.
    pub(super) source: &'t str,
    /// The byte to read next.
    pub(super) at: usize,
    pub(super) definitions: &'t LinkDefinitions,
    pub(super) syntax: Syntax,
    pub(super) tokens: Vec<Token>,
    /// The brackets that are open, the innermost last.
    pub(super) openers: Vec<Opener>,
    /// The index of the one that may start a footnote, if any: there is never
    /// more than one.
    pub(super) footnote_opener: Option<usize>,
    /// The runs of backticks, found when the first is read.
    pub(super) backtick_runs: Option<BacktickRuns>,
    pub(super) last_ends: LastEnds,
    /// Where the last label of a footnote looked at ends.
    pub(super) next_stop: NextStop,
    /// Each destination that no link may lead to, in the order written.
    pub(super) refused: Vec<Range<usize>>,
}

impl<'t> State<'t> {
    /// The state at the start of `source`.
    pub(super) fn new(source: &'t str, definitions: &'t LinkDefinitions, syntax: Syntax) -> Self {
        Self {
            source,
            at: 0,
            definitions,
            syntax,
            tokens: Vec::new(),
            openers: Vec::new(),
            footnote_opener: None,
            backtick_runs: None,
            last_ends: LastEnds::default(),
            next_stop: NextStop::default(),
            refused: Vec::new(),
        }
    }

    /// The text not read yet.
    pub(super) fn rest(&self) -> &'t str {
        &self.source[self.at..]
    }

    /// The byte at `at`, unless that is past the end.
    pub(super) fn byte(&self, at: usize) -> Option<u8> {
        self.source.as_bytes().get(at).copied()
    }

    /// Adds a token for the next `length` bytes, and gives its index.
    pub(super) fn push(&mut self, length: usize, kind: TokenKind) -> usize {
        let range = self.at..self.at + length;
        self.at = range.end;
        self.tokens.push(Token { range, kind });
        self.tokens.len() - 1
    }

    /// Adds the next `length` bytes as text.
    pub(super) fn push_text(&mut self, length: usize) {
        match self.tokens.last_mut() {
            Some(Token {
                range,
                kind: TokenKind::Text,
            }) => {
                range.end += length;
                self.at += length;
            }
            _ => {
                self.push(length, TokenKind::Text);
            }
        }
    }

    /// Notes that no link may lead to the destination written as `range`.
    pub(super) fn refuse(&mut self, range: Range<usize>) {
        // One in parentheses is read again as text, where `<javascript:x>` is
        // refused as an autolink.
        let is_known = self
            .refused
            .last()
            .is_some_and(|last| range.start < last.end);
        if !is_known {
            self.refused.push(range);
        }
    }

    /// Forgets the tokens from index `token` on, which start at byte `at`, so
    /// that the text is read again from there.
    pub(super) fn go_back(&mut self, token: usize, at: usize) {
        self.tokens.truncate(token);
        let kept = self.refused.partition_point(|refused| refused.start < at);
        self.refused.truncate(kept);
        self.at = at;
    }

    /// Takes the spaces off the end of the text just read, and says how many
    /// there were.
    pub(super) fn trim_spaces(&mut self) -> usize {
        let Some(Token {
            range,
            kind: TokenKind::Text,
        }) = self.tokens.last_mut()
        else {
            return 0;
        };
        let text = &self.source[range.clone()];
        let kept = text.trim_end_matches(' ').len();
        range.end = range.start + kept;
        if kept == 0 {
            self.tokens.pop();
        }
        text.len() - kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn token(range: Range<usize>, kind: TokenKind) -> Token {
        Token { range, kind }
    }

    #[test]
    fn test_push_text_goes_on_with_the_text_before() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("ab[cd", &definitions, Syntax::MYST);

        // When
        state.push_text(1);
        state.push_text(1);
        let bracket = state.push(1, TokenKind::Bracket);
        state.push_text(1);

        // Then
        assert_eq!(bracket, 1);
        let expected = [
            token(0..2, TokenKind::Text),
            token(2..3, TokenKind::Bracket),
            token(3..4, TokenKind::Text),
        ];
        assert_eq!(state.tokens, expected);
        assert_eq!((state.rest(), state.byte(4)), ("d", Some(b'd')));
        assert_eq!(state.byte(5), None);
    }

    #[test]
    fn test_refuse_notes_nothing_within_what_is_refused() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("", &definitions, Syntax::MYST);

        // When
        for range in [1..5, 1..5, 3..4, 5..6] {
            state.refuse(range);
        }

        // Then
        assert_eq!(state.refused, [1..5, 5..6]);
    }

    #[test]
    fn test_go_back_forgets_what_was_read_since() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("ab[cd", &definitions, Syntax::MYST);
        state.push_text(2);
        state.refuse(0..1);
        let bracket = state.push(1, TokenKind::Bracket);
        state.push_text(2);
        state.refuse(3..4);

        // When
        state.go_back(bracket, 2);

        // Then
        assert_eq!(state.tokens, [token(0..2, TokenKind::Text)]);
        assert_eq!(state.at, 2);
        assert_eq!(state.refused.len(), 1);
        assert_eq!(state.refused[0], 0..1);
    }

    #[test]
    fn test_trim_spaces_leaves_tabs_and_empties_no_token() {
        // Given
        let definitions = LinkDefinitions::default();
        for (text, spaces, left) in [
            ("a\t  ", 2, Some(0..2)),
            ("  ", 2, None),
            ("a", 0, Some(0..1)),
        ] {
            let mut state = State::new(text, &definitions, Syntax::MYST);
            state.push_text(text.len());

            // When
            let trimmed = state.trim_spaces();

            // Then
            assert_eq!(trimmed, spaces, "{text:?}");
            assert_eq!(state.tokens.pop().map(|token| token.range), left);
        }
    }

    #[test]
    fn test_trim_spaces_looks_at_text_only() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("&#32;", &definitions, Syntax::MYST);
        state.push(5, TokenKind::Entity(" ".to_string()));

        // When / Then
        assert_eq!(state.trim_spaces(), 0);
        assert_eq!(state.tokens.len(), 1);
    }
}
