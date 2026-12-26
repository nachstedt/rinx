//! What a text goes through once before it is read (markdown-it's `normalize`).

use std::borrow::Cow;

/// `text` with every line ending written as `\n` and each NUL character
/// replaced by U+FFFD, as [`crate::parse`] expects it.
///
/// No line or column moves. Borrowed when there is nothing to replace, which
/// is almost always. Text taken out of a normalized document, such as the
/// content of a fence, is normalized already.
#[must_use]
pub fn normalize(text: &str) -> Cow<'_, str> {
    if text.contains(['\r', '\0']) {
        Cow::Owned(
            text.replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\0', "\u{fffd}"),
        )
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_leaves_ordinary_text_borrowed() {
        // Given
        let text = "one\ntwo\n";

        // When
        let normalized = normalize(text);

        // Then
        assert!(matches!(normalized, Cow::Borrowed("one\ntwo\n")));
    }

    #[test]
    fn test_normalize_unifies_line_endings_and_replaces_nul() {
        // Given
        let text = "a\r\nb\rc\0d";

        // When
        let normalized = normalize(text);

        // Then
        assert_eq!(normalized, "a\nb\nc\u{fffd}d");
    }
}
