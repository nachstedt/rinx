//! Naming text in a message on one line.

use std::borrow::Cow;

/// `text` with its control characters written as in Rust, `\n` or `\u{1}`: a
/// link can hold them percent-encoded, and a message naming it would break its
/// line or a terminal's.
#[must_use]
pub fn escape_control_characters(text: &str) -> Cow<'_, str> {
    if !text.contains(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut escaped = String::with_capacity(text.len() + 1);
    for character in text.chars() {
        if character.is_control() {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    Cow::Owned(escaped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape_control_characters_leaves_all_others() {
        // Given
        let cases = [
            ("a \"ü\\n\"", "a \"ü\\n\""),
            ("a\nb\tc", "a\\nb\\tc"),
            ("\u{1}\u{1b}[31m\u{85}", "\\u{1}\\u{1b}[31m\\u{85}"),
        ];

        // When / Then
        for (text, expected) in cases {
            assert_eq!(escape_control_characters(text), expected);
        }
    }
}
