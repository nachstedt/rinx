//! ``:name:` `` with any name: the opening of a role whose name is not fixed.
//!
//! These are the entity roles a schema declares, the roles a document defines
//! with `.. role::`, the roles a library's parse configuration ignores — and
//! every role nothing gives a meaning, which is reported. The names are
//! configurable but their *syntax* is not: it is docutils'
//! [`super::simple_name`], so matching the shape here and checking the name
//! afterwards keeps the role table static.
//!
//! A name holding a colon (``:cpp:class:``) is read whole, so a role of a
//! domain this build does not have is reported under its whole name, rather
//! than read as text followed by a role of the same name in another domain.
//!
//! Read by hand rather than by a regex, which would have to compile the
//! Unicode classes of a simple name in every process that parses a document,
//! and could still not match quite the characters Python calls alphanumeric.

use super::interpreted::{opens_role_text, prefix_role_start};
use super::punctuation::may_open_markup_at;
use super::simple_name::group_ends;

/// Just past the backquote of the ``:name:` `` that `text` starts with, or
/// `None` when it starts with none.
pub(super) fn named_role_at(text: &str) -> Option<usize> {
    let name = text.strip_prefix(':')?;
    let end = group_ends(name).find(|&end| name[end..].starts_with(":`"))?;
    Some(":".len() + end + ":`".len())
}

/// The earliest ``:name:` `` in `text` at or after byte `from`, where the scan
/// resumed, as where it starts and where its text does: one starting where
/// docutils' start-string context allows markup to open, whose backquote opens
/// a role's text.
///
/// Looks for the backquote first: no name holds one, so however many there
/// are, each part of the text is read once.
pub(super) fn find_named_role(text: &str, from: usize) -> Option<(usize, usize)> {
    let seen = &text[from..];
    seen.match_indices('`').find_map(|(backquote, _)| {
        let start = prefix_role_start(&seen[..backquote])?;
        let opened = from + backquote + 1;
        (may_open_markup_at(seen, start) && opens_role_text(text, opened))
            .then_some((from + start, opened))
    })
}

/// The name of the role `matched`, a whole ``:name:`text` ``, is written with,
/// its domain and `external:` prefix included — whose inventory's name may hold
/// what no role's can.
pub(super) fn written_role_name(matched: &str) -> &str {
    matched
        .strip_prefix(':')
        .and_then(|name| name.split_once(":`"))
        .map_or("", |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_named_role_at_reads_every_simple_name() {
        // Given / When / Then
        for name in ["a", "my-role_2", "a.b", "é", "2py", "cpp:class", "c+1"] {
            let text = format!(":{name}:`x` :r:`y`");
            assert_eq!(named_role_at(&text), Some(name.len() + 3), "{name}");
        }
    }

    #[test]
    fn test_named_role_at_refuses_what_is_no_simple_name() {
        // Given / When / Then
        for text in [
            "",
            "x",
            "::`x`",
            ":s-:`x`",
            ":-s:`x`",
            ":a__b:`x`",
            ":a b:`x`",
            ":e\u{301}:`x`",
            ":a: `x`",
            ":a`x`",
            "x :a:`x`",
        ] {
            assert_eq!(named_role_at(text), None, "{text}");
        }
    }

    #[test]
    fn test_find_named_role_passes_over_what_opens_no_role() {
        // Given — a role glued to a word, a name ending in a joiner, text
        // starting with a blank and an inline literal, before the first role
        for skipped in ["é:r:`x` ", ":s-:`x` ", ":r:` x` ", ":r:``x`` ", "`x` "] {
            let text = format!("{skipped}:a.b:`y`");

            // When / Then
            assert_eq!(
                find_named_role(&text, 0),
                Some((skipped.len(), skipped.len() + 6)),
                "{text}"
            );
        }
        assert_eq!(find_named_role("no role `x`", 0), None);
    }

    #[test]
    fn test_find_named_role_reads_from_as_a_text_start() {
        // Given / When / Then
        assert_eq!(find_named_role("word:r:`x`", 0), None);
        assert_eq!(find_named_role("word:r:`x`", 4), Some((4, 8)));
    }

    #[test]
    fn test_written_role_name_is_the_whole_name() {
        // Given / When / Then
        assert_eq!(written_role_name(":cpp:class:`x`"), "cpp:class");
        assert_eq!(written_role_name(":é:`:r:`"), "é");
        assert_eq!(written_role_name(":external+a*b:r:`x`"), "external+a*b:r");
        assert_eq!(written_role_name("`x`"), "");
    }
}
