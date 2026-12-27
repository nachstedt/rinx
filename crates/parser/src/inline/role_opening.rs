//! ``:name:` `` with any name: the opening of a role written before its text.
//!
//! Names are docutils' [simple names](rinx_ast::is_simple_reference_name),
//! whether or not a role answers to them: what a name means is asked once the
//! role is read (see [`super::role_invocation`]), so a role nothing gives a
//! meaning is reported.
//! The one name of another shape is that of a fixed role behind an
//! `external+name:` prefix, whose inventory may hold what no role's name can.
//!
//! A name holding a colon (``:cpp:class:``) is read whole, so a role of a
//! domain this build does not have is reported under its whole name, rather
//! than read as text followed by a role of the same name in another domain.
//!
//! Read by hand rather than by a regex, which would have to compile the
//! Unicode classes of a simple name in every process that parses a document,
//! and could still not match quite the characters Python calls alphanumeric.

use rinx_ast::group_ends;

use super::interpreted::{opens_role_text, prefix_role_start};
use super::punctuation::may_open_markup_at;
use super::role_table::is_fixed_role_name;

/// What the prefix of a role naming an inventory starts with.
const INVENTORY_PREFIX: &str = "external+";

/// The colons a fixed role's name can hold or start with after an
/// `external+name:` prefix: `:external+name:py:func`.
const MAX_COLONS: usize = 3;

/// Just past the backquote of the ``:name:` `` that `text` starts with, or
/// `None` when it starts with none.
///
/// Reads no further than such a name can reach, so asking it at every step of
/// the scan does not cost the rest of the paragraph each time.
pub(super) fn role_opening_at(text: &str) -> Option<usize> {
    let name = text.strip_prefix(':')?;
    let end = simple_name_end(name).or_else(|| inventory_name_end(name))?;
    Some(":".len() + end + ":`".len())
}

/// Where the simple name `text` starts with ends, before a ``:` ``.
fn simple_name_end(text: &str) -> Option<usize> {
    group_ends(text).find(|&end| text[end..].starts_with(":`"))
}

/// Where the fixed role's name `text` starts with ends, before a ``:` ``, when
/// it has an `external+name:` prefix.
fn inventory_name_end(text: &str) -> Option<usize> {
    let inventory = text.strip_prefix(INVENTORY_PREFIX)?;
    let ends_inventory = |c: char| matches!(c, ':' | '`' | '<' | '>' | '+') || c.is_whitespace();
    let colon = inventory.find(ends_inventory)?;
    let role = inventory[colon..].strip_prefix(':')?;
    let end = text.len() - role.len() + simple_name_end(role)?;
    is_fixed_role_name(&text[..end]).then_some(end)
}

/// Where the fixed role with an `external+name:` prefix that ends `before`
/// starts, at its leading colon, as a backquote written after it would make
/// ``:name:`text` ``.
fn inventory_role_start(before: &str) -> Option<usize> {
    let name_end = before.strip_suffix(':')?.len();
    before[..name_end]
        .rmatch_indices(':')
        .take(MAX_COLONS)
        .map(|(colon, _)| colon)
        .find(|colon| {
            let name = &before[colon + 1..name_end];
            name.starts_with(INVENTORY_PREFIX) && is_fixed_role_name(name)
        })
}

/// The earliest ``:name:` `` in `text` at or after byte `from`, where the scan
/// resumed, as where it starts and where its text does: one starting where
/// docutils' start-string context allows markup to open, whose backquote opens
/// a role's text.
///
/// Looks for the backquote first: no name holds one, so however many there
/// are, each part of the text is read a few times at most.
pub(super) fn find_role_opening(text: &str, from: usize) -> Option<(usize, usize)> {
    let seen = &text[from..];
    seen.match_indices('`').find_map(|(backquote, _)| {
        let opened = from + backquote + 1;
        let before = &seen[..backquote];
        if !(before.ends_with(':') && opens_role_text(text, opened)) {
            return None;
        }
        // The one with an inventory starts first, if both are one.
        [inventory_role_start(before), prefix_role_start(before)]
            .into_iter()
            .flatten()
            .find(|&start| may_open_markup_at(seen, start))
            .map(|start| (from + start, opened))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_role_opening_at_reads_every_simple_name() {
        // Given / When / Then
        for name in ["a", "my-role_2", "a.b", "é", "2py", "cpp:class", "c+1"] {
            let text = format!(":{name}:`x` :r:`y`");
            assert_eq!(role_opening_at(&text), Some(name.len() + 3), "{name}");
        }
    }

    #[test]
    fn test_role_opening_at_refuses_what_is_no_simple_name() {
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
            assert_eq!(role_opening_at(text), None, "{text}");
        }
    }

    #[test]
    fn test_find_role_opening_passes_over_what_opens_no_role() {
        // Given — a role glued to a word, a name ending in a joiner, text
        // starting with a blank and an inline literal, before the first role
        for skipped in ["é:r:`x` ", ":s-:`x` ", ":r:` x` ", ":r:``x`` ", "`x` "] {
            let text = format!("{skipped}:a.b:`y`");

            // When / Then
            assert_eq!(
                find_role_opening(&text, 0),
                Some((skipped.len(), skipped.len() + 6)),
                "{text}"
            );
        }
        assert_eq!(find_role_opening("no role `x`", 0), None);
    }

    #[test]
    fn test_find_role_opening_reads_from_as_a_text_start() {
        // Given / When / Then
        assert_eq!(find_role_opening("word:r:`x`", 0), None);
        assert_eq!(find_role_opening("word:r:`x`", 4), Some((4, 8)));
    }

    #[test]
    fn test_role_opening_at_reads_an_inventory_name_before_a_fixed_role_only() {
        // Given / When / Then
        for name in [
            "external+a*b:ref",
            "external+a\0*:Py:Func",
            "external+a*b:macro",
        ] {
            let text = format!(":{name}:`x`");
            assert_eq!(role_opening_at(&text), Some(name.len() + 3), "{name}");
        }
        for text in [
            ":external+a*b:nope:`x`",
            ":external+a*b:math:`x`",
            ":external+a*b:c:class:`x`",
            ":external+a b*:ref:`x`",
            ":external+*:`x`",
            ":external+a*`x`",
        ] {
            assert_eq!(role_opening_at(text), None, "{text}");
        }
    }

    #[test]
    fn test_find_role_opening_reads_an_inventory_name() {
        // Given
        for (text, expected) in [
            ("a :external+a*b:ref:`x`", Some((2, 21))),
            ("(:external+a*:py:func:`x`", Some((1, 23))),
            // Its last part follows a hyphen, so it is a role of its own
            // where the whole is none
            ("a :external+a-:ref:`x`", Some((2, 20))),
            ("a:external+a-:ref:`x`", Some((13, 19))),
            ("a :external+a-:nope:`x`", Some((14, 21))),
            ("a :external+a*:nope:`x`", None),
        ] {
            // When / Then
            assert_eq!(find_role_opening(text, 0), expected, "{text}");
        }
    }

    #[test]
    fn test_inventory_role_start_looks_back_no_further_than_a_name_reaches() {
        // Given / When / Then
        assert_eq!(inventory_role_start(":external+a*:py:func:"), Some(0));
        assert_eq!(inventory_role_start(":external+a*:x:py:func:"), None);
        assert_eq!(inventory_role_start(":ref:"), None);
        assert_eq!(inventory_role_start("a"), None);
    }
}
