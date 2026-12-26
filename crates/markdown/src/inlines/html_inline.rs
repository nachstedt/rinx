//! Raw HTML within a line.

use std::sync::LazyLock;

use regex::Regex;

use super::state::{State, TokenKind};
use crate::html_syntax::{TAG, closes_anchor, compile, opens_anchor};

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

/// Before which byte each end starts last in the text, once that was looked
/// for, so that none is looked for in vain again and again
/// (`html_terminator_last`). 0 if there is none.
#[derive(Debug, Default)]
pub(super) struct LastEnds([Option<usize>; 4]);

impl LastEnds {
    /// The byte after the first `end` in `source` from byte `from` on.
    /// `source` is the same in each call.
    fn find(&mut self, end: End, source: &str, from: usize) -> Option<usize> {
        let written = end.written();
        let find_last = || source.rfind(written).map_or(0, |last| last + 1);
        if from >= *self.0[end as usize].get_or_insert_with(find_last) {
            return None;
        }
        let found = source.get(from..)?.find(written)?;
        Some(from + found + written.len())
    }
}

/// Reads the HTML at `state.at`, and tells whether there is any.
pub(super) fn read(state: &mut State) -> bool {
    let Some(end) = html_end(state.source, state.at, &mut state.last_ends) else {
        return false;
    };
    let tag = &state.source[state.at..end];
    state.open_anchors += anchor_change(tag);
    state.push(end - state.at, TokenKind::Html);
    true
}

/// How many more tags `<a>` are open behind `tag` than before it.
pub(super) fn anchor_change(tag: &str) -> isize {
    isize::from(opens_anchor(tag)) - isize::from(closes_anchor(tag))
}

/// The byte after the HTML that starts at byte `at` of `source`, which is a
/// `<`.
fn html_end(source: &str, at: usize, last: &mut LastEnds) -> Option<usize> {
    let text = &source[at..];
    match text.as_bytes().get(1)? {
        b'?' => last.find(End::Instruction, source, at + 2),
        b'!' if text.starts_with("<!-->") => Some(at + 5),
        b'!' if text.starts_with("<!--->") => Some(at + 6),
        b'!' if text.starts_with("<!--") => last.find(End::Comment, source, at + 4),
        b'!' if text.starts_with("<![CDATA[") => last.find(End::CharacterData, source, at + 9),
        b'!' if text.as_bytes().get(2)?.is_ascii_alphabetic() => {
            last.find(End::Declaration, source, at + 3)
        }
        b'!' => None,
        _ => TAG_AT_START.find(text).map(|found| at + found.end()),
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
    fn test_html_end_of_each_kind() {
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
            let source = format!("é{text}");
            let end = html_end(&source, 2, &mut LastEnds::default());

            // Then
            assert_eq!(end.map(|end| &source[2..end]), expected, "{text}");
        }
    }

    #[test]
    fn test_find_gives_the_first_end_in_any_order() {
        // Given
        let mut last = LastEnds::default();
        let source = "a-->b-->c";

        // When
        let found = [6, 2, 1, 5, 9, 99].map(|from| last.find(End::Comment, source, from));

        // Then
        assert_eq!(found, [None, Some(8), Some(4), Some(8), None, None]);
        assert_eq!(last.find(End::Instruction, source, 0), None);
        assert_eq!(last.find(End::Declaration, source, 0), Some(4));
    }

    #[test]
    fn test_find_remembers_where_an_end_stands_last() {
        // Given
        let mut last = LastEnds::default();
        last.find(End::Comment, "a", 0);

        // When
        let found = last.find(End::Comment, "-->", 0);

        // Then — the text is not even looked at
        assert_eq!(found, None);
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
