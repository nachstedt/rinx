//! The one place that decides what of a file's text the parser sees.
//!
//! docutils reads a source with Python's universal newlines, so `\r\n`, `\n`
//! and a lone `\r` (classic Mac line endings) each end a line — as they do for
//! the language server protocol and VS Code. Its encoding is `utf-8-sig`, which
//! takes the byte order mark some editors write for no text, as those editors
//! do. The parser splits lines at `\n` alone, so every text it reads passes
//! through [`source_text`] first: the document, `rst_prolog` and `rst_epilog`,
//! and each file a directive or a Jinja template reads.

use std::borrow::Cow;

/// `text` without a byte order mark and with every line ending written as `\n`.
///
/// `\r\n` becomes `\n` and a lone `\r` becomes `\n`, so each ending stays one
/// character wide or is dropped with its `\r\n` partner, and columns are
/// unchanged. On the first line they count from behind the mark, as an editor
/// does. Borrowed when `text` holds no `\r`, which is almost always.
#[must_use]
pub fn source_text(text: &str) -> Cow<'_, str> {
    let text = without_byte_order_mark(text);
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// `text` without the one byte order mark it may start with.
#[must_use]
pub fn without_byte_order_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_source_text_leaves_newline_text_borrowed() {
        // Given
        let text = "one\ntwo\n";

        // When
        let normalized = source_text(text);

        // Then
        assert!(matches!(normalized, Cow::Borrowed("one\ntwo\n")));
    }

    #[test]
    fn test_without_byte_order_mark_drops_one_at_the_start() {
        // Given / When / Then
        assert_eq!(without_byte_order_mark("\u{feff}a"), "a");
        assert_eq!(without_byte_order_mark("\u{feff}\u{feff}a"), "\u{feff}a");
        assert_eq!(without_byte_order_mark("a\u{feff}"), "a\u{feff}");
        assert_eq!(source_text("\u{feff}a\r\nb"), "a\nb");
    }

    #[test]
    fn test_a_byte_order_mark_changes_nothing_a_document_says() {
        // Given
        let texts = [
            ("a.rst", ":orphan:\n\nTitle :nope:`x`\n================\n"),
            ("a.md", "---\norphan: true\nb: *c\n---\n\n# T\n"),
            ("a.md", "# Title [a][] <!-- b -->\n\n~~~{nope}\n~~~\n"),
        ];

        for (path, text) in texts {
            // When — positions included
            let marked = crate::parse_document(path, &format!("\u{feff}{text}"));

            // Then
            assert_eq!(marked, crate::parse_document(path, text), "{path}");
        }
    }

    #[test]
    fn test_source_text_rewrites_crlf_and_lone_cr() {
        // Given
        let text = "a\r\nb\rc\n\r\r\n";

        // When
        let normalized = source_text(text);

        // Then
        assert_eq!(normalized, "a\nb\nc\n\n\n");
    }
}
