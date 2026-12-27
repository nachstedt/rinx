//! Sphinx's `Display text <target>` syntax of a role, which several unrelated
//! roles share: `:ref:`, `:term:`, the domain-object roles and more.
//!
//! An entry of a `.. toctree::` and a hyperlink are written alike, but split by
//! rules of their own, as in Sphinx and docutils: see `split_entry_title` in
//! `directives/toctree.rs` and [`link_target_bytes`].

use std::ops::Range;

use crate::inline::{EscapedText, MARKER, is_escaped_at};

/// Splits `content`, the text of a role with a marker for each escaping
/// backslash, on the optional explicit-title syntax (`Display text <target>`).
/// Returns `None` when there is no explicit title. The halves keep their
/// markers.
pub(crate) fn split_explicit_title(content: &str) -> Option<(String, String)> {
    let (open, close) = angle_brackets(content)?;
    let display = content[..open].trim().to_string();
    let target = content[open + 1..close].trim().to_string();
    Some((display, target))
}

/// The byte offsets of the explicit title's `<` and its `>`, when `content`
/// has one, by the rule of Sphinx's `ReferenceRole.explicit_title_re`,
/// `^(.+?)\s*(?<!\x00)<(.*?)>$`: the first `<` that is not escaped and has a
/// title before it, and the `>` that ends the content.
///
/// A title is more than blanks here. Sphinx takes a blank one, which gives a
/// link nobody can see.
fn angle_brackets(content: &str) -> Option<(usize, usize)> {
    let close = content.strip_suffix('>')?.len();
    let is_blank = |character: char| character.is_whitespace() || character == MARKER;
    let title = content.find(|character| !is_blank(character))?;
    let open = content[..close]
        .match_indices('<')
        .map(|(open, _)| open)
        .find(|&open| open > title && !is_escaped_at(content, open))?;
    Some((open, close))
}

/// Where a role's target stands in its `content` — what its backquotes hold
/// in reStructuredText, backslashes included — as a range of character
/// indices: inside the angle brackets of an explicit title, else the whole
/// content, without the blanks around it.
///
/// The same split every role reads its target with, so an editor rewriting a
/// target rewrites what the parser read.
#[must_use]
pub fn role_target_range(content: &str) -> Range<usize> {
    let target = target_bytes(EscapedText::new(content).as_str());
    let chars = |bytes: usize| content[..bytes].chars().count();
    chars(target.start)..chars(target.end)
}

/// [`role_target_range`] counted in bytes, of a `content` with a marker for
/// each escaping backslash. A marker is as long as the backslash.
pub(crate) fn target_bytes(content: &str) -> Range<usize> {
    trimmed_between(content, angle_brackets(content))
}

/// Where the address stands in the `content` of a hyperlink,
/// `` `text <address>`_ ``: inside its angle brackets, else the whole content.
/// docutils' `embedded_link` allows no `<` in the address and needs no text.
pub(crate) fn link_target_bytes(content: &str) -> Range<usize> {
    let brackets = content.rfind('<').and_then(|open| {
        let length = content[open..].find('>')?;
        Some((open, open + length))
    });
    trimmed_between(content, brackets)
}

/// The bytes of `content` between `brackets`, or all of them without any, less
/// the blanks around.
fn trimmed_between(content: &str, brackets: Option<(usize, usize)>) -> Range<usize> {
    let (start, end) = brackets.map_or((0, content.len()), |(open, close)| (open + 1, close));
    let target = &content[start..end];
    let start = start + (target.len() - target.trim_start().len());
    start..start + target.trim().len()
}

/// Splits content on the optional explicit-title syntax, returning
/// `(display, target)` — both equal to `content` when there is no explicit
/// title.
///
/// This is the form a role wants, where an absent title simply means the
/// target is also the link text.
fn split_display_and_target(content: &str) -> (String, String) {
    split_explicit_title(content).unwrap_or_else(|| (content.to_string(), content.to_string()))
}

/// Reads the text of a cross-reference role that shows its bare target, as
/// `(display, target, link)`.
///
/// A leading `!` makes `link` `false`: the reference is shown and never looked
/// up. What is shown is then everything after the `!`, an angle-bracketed
/// target included, since Sphinx's `XRefRole` splits no title off it.
pub(crate) fn split_unless_unlinked(content: &str) -> (String, String, bool) {
    if let Some(text) = content.strip_prefix('!') {
        return (text.to_string(), text.to_string(), false);
    }
    let (display, target) = split_display_and_target(content);
    (display, target, true)
}

/// Splits content on the optional explicit-title syntax, returning
/// `(title, target)` with `title` absent when none was written.
///
/// The form a role wants when its link text for a bare target is not the
/// target itself but something only a later phase can look up — `:ref:`,
/// whose bare form shows the title of the section the label points at.
pub(crate) fn split_optional_title(content: &str) -> (Option<String>, String) {
    match split_explicit_title(content) {
        Some((title, target)) => (Some(title), target),
        None => (None, content.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text `role_target_range` finds in `content`.
    fn target_of(content: &str) -> String {
        let range = role_target_range(content);
        content
            .chars()
            .skip(range.start)
            .take(range.len())
            .collect()
    }

    #[test]
    fn test_role_target_range_is_the_whole_content_without_an_explicit_title() {
        // When / Then
        assert_eq!(target_of("install"), "install");
        assert_eq!(role_target_range(" install "), 1..8);
    }

    #[test]
    fn test_role_target_range_is_inside_the_angle_brackets_of_a_title() {
        // When / Then — counted in characters, past the blanks
        assert_eq!(target_of("Mise en place <install>"), "install");
        assert_eq!(role_target_range("Café < install >"), 7..14);
    }

    #[test]
    fn test_role_target_range_splits_where_the_parser_splits() {
        // Given — a title holding a `<` of its own
        let content = "a < b <target>";

        // When / Then
        assert_eq!(
            Some(target_of(content)),
            split_explicit_title(content).map(|(_, target)| target)
        );
    }

    #[test]
    fn test_role_target_range_passes_over_an_escaped_bracket() {
        // Given / When / Then — an escaped backslash escapes nothing
        assert_eq!(target_of(r"é\<a>"), r"é\<a>");
        assert_eq!(target_of(r"é\\<a>"), "a");
        assert_eq!(target_of(r"é\<a> <b>"), "b");
    }

    #[test]
    fn test_link_target_bytes_is_inside_the_last_brackets() {
        // Given
        let target = |content: &'static str| &content[link_target_bytes(content)];

        // When / Then
        assert_eq!(target("a < b <https://c.org>"), "https://c.org");
        assert_eq!(target("< https://c.org >"), "https://c.org");
        assert_eq!(target(" a name "), "a name");
    }

    #[test]
    fn test_trimmed_between_leaves_out_the_blanks() {
        // Given / When / Then
        assert_eq!(trimmed_between(" a ", None), 1..2);
        assert_eq!(trimmed_between("a < b >", Some((2, 6))), 4..5);
    }

    #[test]
    fn test_split_optional_title_keeps_a_written_title() {
        // Given
        let content = "Getting started <intro>";

        // When
        let split = split_optional_title(content);

        // Then
        assert_eq!(
            split,
            (Some("Getting started".to_string()), "intro".to_string())
        );
    }

    #[test]
    fn test_split_optional_title_reports_no_title_for_a_bare_target() {
        // Given
        let content = "intro";

        // When
        let split = split_optional_title(content);

        // Then
        assert_eq!(split, (None, "intro".to_string()));
    }

    #[test]
    fn test_split_explicit_title_splits_display_from_target() {
        // Given
        let content = "Getting started <intro>";

        // When
        let split = split_explicit_title(content);

        // Then
        assert_eq!(
            split,
            Some(("Getting started".to_string(), "intro".to_string()))
        );
    }

    #[test]
    fn test_split_explicit_title_trims_whitespace_around_both_halves() {
        // Given
        let content = "  Getting started   <  intro  >";

        // When
        let split = split_explicit_title(content);

        // Then
        assert_eq!(
            split,
            Some(("Getting started".to_string(), "intro".to_string()))
        );
    }

    #[test]
    fn test_split_explicit_title_returns_none_without_angle_brackets() {
        // Given
        let content = "intro";

        // When
        let split = split_explicit_title(content);

        // Then
        assert_eq!(split, None);
    }

    #[test]
    fn test_split_explicit_title_returns_none_when_the_bracket_is_unclosed() {
        // Given
        let content = "Getting started <intro";

        // When
        let split = split_explicit_title(content);

        // Then
        assert_eq!(split, None);
    }

    #[test]
    fn test_split_explicit_title_splits_as_sphinx_does() {
        // Given — what `ReferenceRole` makes of each
        let cases = [
            ("a <b> <c>", Some(("a", "b> <c"))),
            ("f <a.<locals>.b>", Some(("f", "a.<locals>.b"))),
            ("a <b>>", Some(("a", "b>"))),
            ("a<b>", Some(("a", "b"))),
            ("a <>", Some(("a", ""))),
            ("<b> <c>", Some(("<b>", "c"))),
            ("a\n<b>", Some(("a", "b"))),
            ("<b>", None),
            ("a <b> c", None),
            ("a <b> ", None),
            ("a > b", None),
            // Escaped, the brackets are the text's own.
            ("a\u{0}<b\u{0}>", None),
            ("V\u{0}<T> x <b>", Some(("V\u{0}<T> x", "b"))),
        ];

        for (content, expected) in cases {
            // When
            let split = split_explicit_title(content);

            // Then
            let expected = expected.map(|(title, target)| (title.to_string(), target.to_string()));
            assert_eq!(split, expected, "{content:?}");
        }
    }

    #[test]
    fn test_split_explicit_title_takes_no_blank_title() {
        // Given / When / Then
        for content in [" <b>", "\u{0} <b>"] {
            assert_eq!(split_explicit_title(content), None, "{content:?}");
        }
    }

    #[test]
    fn test_split_display_and_target_repeats_the_content_without_a_title() {
        // Given
        let content = "intro";

        // When
        let (display, target) = split_display_and_target(content);

        // Then
        assert_eq!(display, "intro");
        assert_eq!(target, "intro");
    }

    #[test]
    fn test_split_display_and_target_splits_when_a_title_is_written() {
        // Given
        let content = "Getting started <intro>";

        // When
        let (display, target) = split_display_and_target(content);

        // Then
        assert_eq!(display, "Getting started");
        assert_eq!(target, "intro");
    }

    #[test]
    fn test_split_unless_unlinked_splits_no_title_after_a_bang() {
        for (content, display, target, link) in [
            ("intro", "intro", "intro", true),
            ("Start <intro>", "Start", "intro", true),
            ("Start <!intro>", "Start", "!intro", true),
            ("!intro", "intro", "intro", false),
            ("!Start <intro>", "Start <intro>", "Start <intro>", false),
            ("! a", " a", " a", false),
            ("!", "", "", false),
        ] {
            // Given / When
            let split = split_unless_unlinked(content);

            // Then
            let expected = (display.to_string(), target.to_string(), link);
            assert_eq!(split, expected, "{content:?}");
        }
    }
}
