//! Raw HTML within a line.

use std::sync::LazyLock;

use regex::Regex;

use super::state::{State, TokenKind};
use crate::html_syntax::{TAG, compile};

/// An opening or closing tag at the start of a text. Where one ends without
/// matching, the search ends as well, and quotes can lead past at most two
/// other `<`: so many attempts cost no more than the text is long.
static TAG_AT_START: LazyLock<Regex> = LazyLock::new(|| compile(&format!("^(?:{TAG})")));

/// What HTML other than a tag ends with.
#[derive(Debug, Clone, Copy)]
enum End {
    Comment,
    Instruction,
    Declaration,
    CharacterData,
}

impl End {
    const fn written(self) -> &'static str {
        match self {
            Self::Comment => "-->",
            Self::Instruction => "?>",
            Self::Declaration => ">",
            Self::CharacterData => "]]>",
        }
    }
}

/// The ends that do not occur in the rest of the text, so that each is looked
/// for in vain only once (`html_terminator_last`).
#[derive(Debug, Default)]
pub(super) struct MissingEnds([bool; 4]);

impl MissingEnds {
    /// The byte after the first `end` in `text` from byte `from` on. `text`
    /// starts no earlier than that of the call before.
    fn find(&mut self, end: End, text: &str, from: usize) -> Option<usize> {
        let is_missing = &mut self.0[end as usize];
        if *is_missing {
            return None;
        }
        let found = text.get(from..).and_then(|rest| rest.find(end.written()));
        *is_missing = found.is_none();
        Some(from + found? + end.written().len())
    }
}

/// Reads the HTML at `state.at`, and tells whether there is any.
pub(super) fn read(state: &mut State) -> bool {
    let text = state.rest();
    let Some(length) = html_length(text, &mut state.missing_ends) else {
        return false;
    };
    state.push(length, TokenKind::Html);
    true
}

/// How long the HTML at the start of `text` is, which starts with `<`.
fn html_length(text: &str, missing: &mut MissingEnds) -> Option<usize> {
    match text.as_bytes().get(1)? {
        b'?' => missing.find(End::Instruction, text, 2),
        b'!' if text.starts_with("<!-->") => Some(5),
        b'!' if text.starts_with("<!--->") => Some(6),
        b'!' if text.starts_with("<!--") => missing.find(End::Comment, text, 4),
        b'!' if text.starts_with("<![CDATA[") => missing.find(End::CharacterData, text, 9),
        b'!' if text.as_bytes().get(2)?.is_ascii_alphabetic() => {
            missing.find(End::Declaration, text, 3)
        }
        b'!' => None,
        _ => TAG_AT_START.find(text).map(|found| found.end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::read as outline;

    #[test]
    fn test_read_takes_html_over_lines() {
        // Given / When / Then
        assert_eq!(outline("a<b\nc='*'>*d*"), "a{html <b\nc='*'>}{em d}");
        assert_eq!(outline("<1>"), "<1>");
        assert_eq!(outline("<!--a--><!--b"), "{html <!--a-->}<!--b");
    }

    #[test]
    fn test_html_length_of_each_kind() {
        // Given
        let cases = [
            ("<a b> c>", Some("<a b>")),
            ("</a > c>", Some("</a >")),
            ("<?a?>?>", Some("<?a?>")),
            ("<?>", None),
            ("<!-->-->", Some("<!-->")),
            ("<!--->-->", Some("<!--->")),
            ("<!---->-->", Some("<!---->")),
            ("<!--a--b-->", Some("<!--a--b-->")),
            ("<!A b>>", Some("<!A b>")),
            ("<!>", None),
            ("<!", None),
            ("<", None),
            ("<![CDATA[>]]>", Some("<![CDATA[>]]>")),
            ("<![CDATA[>", None),
            ("<é>", None),
        ];

        for (text, expected) in cases {
            // When
            let length = html_length(text, &mut MissingEnds::default());

            // Then
            assert_eq!(length.map(|length| &text[..length]), expected, "{text}");
        }
    }

    #[test]
    fn test_find_remembers_that_an_end_is_missing() {
        // Given
        let mut missing = MissingEnds::default();
        assert_eq!(missing.find(End::Comment, "a-->b", 1), Some(4));

        // When
        let first = missing.find(End::Comment, "a", 0);
        let second = missing.find(End::Comment, "-->", 0);

        // Then — the second is not even looked at
        assert_eq!((first, second), (None, None));
        assert_eq!(missing.find(End::Instruction, "?>", 0), Some(2));
        assert_eq!(missing.find(End::Declaration, "a", 5), None);
    }

    #[test]
    fn test_written_ends_are_those_of_html() {
        // Given
        let ends = [
            End::Comment,
            End::Instruction,
            End::Declaration,
            End::CharacterData,
        ];

        // When / Then
        assert_eq!(ends.map(End::written), ["-->", "?>", ">", "]]>"]);
    }
}
