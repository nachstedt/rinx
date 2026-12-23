//! docutils' `convert_whitespace`: a form feed or vertical tab in text read as
//! reStructuredText is a space.
//!
//! It applies to the text the parser is about to read, once a template is
//! rendered and an include's part is selected: the document and an
//! `.. include::`d fragment. A file shown rather than parsed
//! (`.. literalinclude::`, `:literal:`) keeps both characters, as in docutils,
//! and an include's `:start-after:` is compared with the file as written.
//! `rst_prolog` and `rst_epilog` are left alone too, since Sphinx does not
//! convert them: there these characters are among the ones that end a line.

use std::borrow::Cow;

/// `text` with each form feed and vertical tab replaced by a space.
///
/// One character for one character, so no line or column moves. Borrowed when
/// `text` holds neither, which is almost always.
pub(crate) fn vertical_whitespace_as_spaces(text: &str) -> Cow<'_, str> {
    const VERTICAL_WHITESPACE: [char; 2] = ['\u{b}', '\u{c}'];
    if text.contains(VERTICAL_WHITESPACE) {
        Cow::Owned(text.replace(VERTICAL_WHITESPACE, " "))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vertical_whitespace_as_spaces_leaves_other_text_borrowed() {
        // Given
        let text = "one\ttwo\n";

        // When
        let converted = vertical_whitespace_as_spaces(text);

        // Then
        assert!(matches!(converted, Cow::Borrowed("one\ttwo\n")));
    }

    #[test]
    fn test_vertical_whitespace_as_spaces_replaces_each_with_one_space() {
        // Given
        let text = "\u{c}a\u{b}\u{c}b\n";

        // When
        let converted = vertical_whitespace_as_spaces(text);

        // Then
        assert_eq!(converted, " a  b\n");
    }
}
