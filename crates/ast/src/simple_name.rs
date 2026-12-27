//! docutils' `simplename`, the one shape of name the scan reads unquoted: a
//! simple reference's (`name_`, `name__`) and a role's (``:name:`text` ``,
//! `` `text`:name: ``).
//!
//! docutils spells it `(?:(?!_)\w)+(?:[-._+:](?:(?!_)\w)+)*` — word characters
//! other than `_`, in groups joined by single hyphens, periods, underscores,
//! plus signs or colons. Every reader of such a name walks its groups through
//! here, so a name the scan matches, a role it recognizes and a name an editor
//! may write without backquotes are one definition.

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::source_format::SourceFormat;

/// Whether `c` is a word character of a simple name: Python's `str.isalnum`,
/// which is what docutils' `\w` without `_` amounts to — a letter or a number
/// by general category.
///
/// Neither `char::is_alphanumeric` nor the `regex` crate's `\w`: both also
/// take combining marks (`café` written with U+0301, Devanagari vowel signs),
/// and `\w` takes connector punctuation (`‿`), all of which end a docutils
/// name.
#[must_use]
pub fn is_name_char(c: char) -> bool {
    use GeneralCategory::{
        DecimalNumber, LetterNumber, LowercaseLetter, ModifierLetter, OtherLetter, OtherNumber,
        TitlecaseLetter, UppercaseLetter,
    };
    matches!(
        get_general_category(c),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | DecimalNumber
            | LetterNumber
            | OtherNumber
    )
}

/// Whether `c` may join two groups of a simple name.
fn is_joiner(c: char) -> bool {
    matches!(c, '-' | '.' | '_' | '+' | ':')
}

/// Where each word group of the simple name `text` starts with ends, as byte
/// offsets into `text`, shortest name first — the ends a name read greedily
/// could backtrack to. Empty when `text` starts with no word character.
pub fn group_ends(text: &str) -> impl Iterator<Item = usize> {
    group_edges(text.char_indices().map(|(i, c)| (c, i + c.len_utf8())))
}

/// Where each word group of the simple name `text` ends with starts, as byte
/// offsets into `text`, shortest name first: [`group_ends`] read backwards.
pub fn group_starts_before(text: &str) -> impl Iterator<Item = usize> {
    group_edges(text.char_indices().rev().map(|(i, c)| (c, i)))
}

/// The far edge of each word group of the simple name that `chars` walks
/// through, nearest group first. Each character comes with its far edge in the
/// walk's direction, so one walk reads a name forwards and backwards alike —
/// the grammar is symmetric.
fn group_edges(chars: impl Iterator<Item = (char, usize)>) -> impl Iterator<Item = usize> {
    let mut chars = chars.peekable();
    let mut first_group = true;
    std::iter::from_fn(move || {
        if !first_group {
            // A further group needs exactly one joiner, then a word character.
            chars.next_if(|&(c, _)| is_joiner(c))?;
            chars.peek().filter(|&&(c, _)| is_name_char(c))?;
        }
        first_group = false;
        let mut edge = None;
        while let Some((_, far_edge)) = chars.next_if(|&(c, _)| is_name_char(c)) {
            edge = Some(far_edge);
        }
        edge
    })
    .fuse()
}

/// Whether `name` is what docutils calls a simple reference name, and so may
/// be written `name_` without backquotes, or name a role or a directive.
#[must_use]
pub fn is_simple_reference_name(name: &str) -> bool {
    group_ends(name).last() == Some(name.len())
}

/// Whether a document of `format` can write `name` as a role's: a simple name
/// in reStructuredText, and in Markdown what the plugin `myst_role` takes,
/// `a__b` too, but ASCII alone and no period.
#[must_use]
pub fn is_role_name(name: &str, format: SourceFormat) -> bool {
    match format {
        SourceFormat::Rst => is_simple_reference_name(name),
        SourceFormat::Markdown => {
            let is_in_name = |byte: u8| byte.is_ascii_alphanumeric() || b"_-+:".contains(&byte);
            !name.is_empty() && name.bytes().all(is_in_name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_name_char_takes_letters_and_numbers_of_any_script() {
        // Given / When / Then
        for c in ['a', 'Z', '7', 'ö', 'ß', '𐬀', '٣', 'Ⅷ', '²', '語'] {
            assert!(is_name_char(c), "{c:?}");
        }
    }

    #[test]
    fn test_is_name_char_refuses_what_python_isalnum_refuses() {
        // Given — the underscore, a combining acute, a Devanagari vowel sign,
        // connector punctuation, the escape marker and a joiner
        // When / Then
        for c in ['_', '\u{301}', '\u{93e}', '‿', '\u{0}', '-', ' '] {
            assert!(!is_name_char(c), "{c:?}");
        }
    }

    #[test]
    fn test_is_joiner_takes_exactly_docutils_five() {
        // Given / When / Then
        for c in ['-', '.', '_', '+', ':'] {
            assert!(is_joiner(c), "{c:?}");
        }
        for c in ['/', '=', '‐', 'a'] {
            assert!(!is_joiner(c), "{c:?}");
        }
    }

    #[test]
    fn test_group_ends_lists_every_end_a_name_could_stop_at() {
        // Given / When / Then
        assert_eq!(group_ends("a-bc.d rest").collect::<Vec<_>>(), [1, 4, 6]);
        assert_eq!(group_ends("größe_").collect::<Vec<_>>(), ["größe".len()]);
    }

    #[test]
    fn test_group_ends_stops_at_a_joiner_no_group_follows() {
        // Given / When / Then
        assert_eq!(group_ends("a--b").collect::<Vec<_>>(), [1]);
        assert_eq!(group_ends("a_").collect::<Vec<_>>(), [1]);
        assert_eq!(group_ends("a_ b").collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn test_group_ends_is_empty_without_a_leading_word_character() {
        // Given / When / Then
        for text in ["", "-a", "_a", " a", "\u{0}a"] {
            assert_eq!(group_ends(text).next(), None, "{text:?}");
        }
    }

    #[test]
    fn test_group_starts_before_reads_the_name_backwards() {
        // Given / When / Then
        assert_eq!(group_starts_before("x :py:mod").collect::<Vec<_>>(), [6, 3]);
        assert_eq!(group_starts_before("a--b").collect::<Vec<_>>(), [3]);
        assert_eq!(group_starts_before("a-").next(), None);
    }

    #[test]
    fn test_is_simple_reference_name_follows_docutils() {
        // Given / When / Then
        for simple in [
            "install",
            "setup-guide",
            "a.b",
            "py:mod",
            "c+1",
            "größe",
            "٣",
            "foo_bar",
        ] {
            assert!(is_simple_reference_name(simple), "{simple}");
        }
        for quoted in [
            "",
            "two words",
            "-lead",
            "trail-",
            "a--b",
            "a_",
            "c++1",
            "a__b",
            "café\u{301}",
        ] {
            assert!(!is_simple_reference_name(quoted), "{quoted}");
        }
    }

    #[test]
    fn test_is_role_name_depends_on_the_format() {
        // Given
        let cases = [
            ("py:func", true, true),
            ("a.b", true, false),
            ("größe", true, false),
            ("a__b", false, true),
            ("-x", false, true),
            ("a b", false, false),
            ("", false, false),
        ];

        for (name, in_rst, in_markdown) in cases {
            // When / Then
            assert_eq!(is_role_name(name, SourceFormat::Rst), in_rst, "{name:?}");
            assert_eq!(
                is_role_name(name, SourceFormat::Markdown),
                in_markdown,
                "{name:?}"
            );
        }
    }
}
