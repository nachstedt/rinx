//! Backslashes.

use super::newline;
use super::state::{State, TokenKind};
use crate::unescape::escaped_character;

/// Reads the backslash at `state.at` with what it escapes: punctuation, or a
/// line ending, which it makes a hard break. Before anything else it is text.
pub(super) fn read(state: &mut State) {
    let start = state.at;
    if state.byte(start + 1) == Some(b'\n') {
        newline::push(state, start, start + 2, TokenKind::HardBreak);
    } else if let Some(character) = escaped_character(state.rest()) {
        state.push(2, TokenKind::Escaped(character));
    } else {
        state.push_text(1);
    }
}

#[cfg(test)]
mod tests {
    use crate::inlines::test_support::read as outline;

    #[test]
    fn test_read_escapes_punctuation_and_line_endings() {
        // Given / When / Then
        assert_eq!(outline(r"\*a\*"), r"{\*}a{\*}");
        assert_eq!(outline("a\\\n  b"), "a{hard}b");
        assert_eq!(outline(r"\a\é\"), r"\a\é\");
        assert_eq!(outline("\\  \nb"), "\\{hard}b");
        assert_eq!(outline("\\ \nb"), "\\{soft}b");
    }
}
