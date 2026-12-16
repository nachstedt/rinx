//! The one place a source's line endings are decided.
//!
//! docutils reads a source with Python's universal newlines, so `\r\n`, `\n`
//! and a lone `\r` (classic Mac line endings) each end a line — as they do for
//! the language server protocol and VS Code. The parser splits lines at `\n`
//! alone, so every text it reads passes through [`universal_newlines`] first:
//! the document, `rst_prolog` and `rst_epilog`, and each file a directive or a
//! Jinja template reads.

use std::borrow::Cow;

/// `text` with every line ending written as `\n`.
///
/// `\r\n` becomes `\n` and a lone `\r` becomes `\n`, so each ending stays one
/// character wide or is dropped with its `\r\n` partner, and columns are
/// unchanged. Borrowed when `text` holds no `\r`, which is almost always.
#[must_use]
pub fn universal_newlines(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_universal_newlines_leaves_newline_text_borrowed() {
        // Given
        let text = "one\ntwo\n";

        // When
        let normalized = universal_newlines(text);

        // Then
        assert!(matches!(normalized, Cow::Borrowed("one\ntwo\n")));
    }

    #[test]
    fn test_universal_newlines_rewrites_crlf_and_lone_cr() {
        // Given
        let text = "a\r\nb\rc\n\r\r\n";

        // When
        let normalized = universal_newlines(text);

        // Then
        assert_eq!(normalized, "a\nb\nc\n\n\n");
    }
}
