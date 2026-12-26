//! Line endings.

use super::state::{State, Token, TokenKind};
use crate::options::Feature;

/// Reads the line ending at `state.at`, with the spaces before it and the
/// spaces and tabs after it.
///
/// Where that is turned off, no spaces make a hard break. markdown-it keeps
/// them in the text then, which looks the same on a page.
pub(super) fn read(state: &mut State) {
    let spaces = state.trim_spaces();
    let kind = if spaces >= 2 && state.syntax.has(Feature::LineEnding) {
        TokenKind::HardBreak
    } else {
        TokenKind::SoftBreak
    };
    push(state, state.at - spaces, state.at + 1, kind);
}

/// Adds the line break from `start` to the byte `end` after its line ending,
/// and the spaces and tabs after that.
pub(super) fn push(state: &mut State, start: usize, end: usize, kind: TokenKind) {
    let rest = &state.source[end..];
    state.at = state.source.len() - rest.trim_start_matches([' ', '\t']).len();
    let range = start..state.at;
    state.tokens.push(Token { range, kind });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::{read as outline, tokens};

    #[test]
    fn test_read_tells_soft_from_hard_breaks() {
        // Given / When / Then
        assert_eq!(outline("a\nb"), "a{soft}b");
        assert_eq!(outline("a \n \tb"), "a{soft}b");
        assert_eq!(outline("a   \nb"), "a{hard}b");
        assert_eq!(outline("a \t\nb"), "a \t{soft}b");
        assert_eq!(outline("*a*  \nb"), "{em a}{hard}b");
        assert_eq!(outline("[  \nb"), "[{hard}b");
    }

    #[test]
    fn test_read_makes_no_hard_break_when_told_so() {
        // Given
        let definitions = crate::LinkDefinitions::default();
        let options = crate::Options {
            syntax: crate::Syntax::MYST.without(Feature::LineEnding),
            ..crate::Options::myst(1)
        };
        let mut state = State::new("a  \n b", &definitions, &options);

        // When
        crate::inlines::tokenize::tokenize(&mut state);

        // Then
        assert_eq!(state.tokens[1].kind, TokenKind::SoftBreak);
        assert_eq!(state.tokens[1].range, 1..5);
    }

    #[test]
    fn test_push_takes_the_spaces_around() {
        // Given
        let is_break =
            |token: &Token| matches!(token.kind, TokenKind::SoftBreak | TokenKind::HardBreak);

        // When
        let breaks = tokens("a \n\t b  \nc\\\n d", is_break);

        // Then
        assert_eq!(breaks, [" \n\t ", "  \n", "\\\n "]);
    }
}
