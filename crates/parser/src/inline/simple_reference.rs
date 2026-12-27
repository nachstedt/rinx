//! Simple hyperlink references, `name_` and the anonymous `name__`: a
//! [simple name](rinx_ast::is_simple_reference_name) followed by its suffix,
//! recognized where docutils' start-string and end-string context rules allow
//! inline markup.
//!
//! Scanned here rather than matched by a pattern of the role table, because
//! whether a name may start depends on the character before it, which a
//! pattern cannot look behind at.

use rinx_ast::{HyperlinkTarget, InlineNode, TargetName, group_ends, is_name_char};

use super::markup::one_text;
use super::punctuation::{can_follow_end_string, can_precede_start_string};

/// The earliest simple reference in `text` at or after byte `from`, where
/// the scan resumed, as its start and end offsets and its node. Nothing
/// before `from` is seen: a name may start right there.
///
/// A name may start where docutils' start-string context allows. From there
/// it is read as docutils' pattern reads it — see [`read_reference`].
///
/// Linear in the text: when no reading of the name starting at some
/// character ends in a reference, neither does any reading of a name starting
/// later inside it. Such a name can only end where the longer one could, and
/// whether a suffix ends a reference depends only on where it is. So the scan
/// resumes after the whole name rather than at its next character.
pub(super) fn find_simple_reference(text: &str, from: usize) -> Option<(usize, usize, InlineNode)> {
    let mut previous = None;
    let mut resume_at = from;
    for (offset, c) in text[from..].char_indices() {
        let start = from + offset;
        let before = previous.replace(c);
        if start < resume_at
            || !is_name_char(c)
            || before.is_some_and(|before| !can_precede_start_string(before))
        {
            continue;
        }
        match read_reference(text, start) {
            Ok(found) => return Some(found),
            Err(name_end) => resume_at = name_end,
        }
    }
    None
}

/// The simple reference starting right at byte `from` of `text`, where the
/// scan resumed, or `None` when none starts there.
pub(super) fn simple_reference_at(text: &str, from: usize) -> Option<(usize, usize, InlineNode)> {
    let first = text[from..].chars().next()?;
    if !is_name_char(first) {
        return None;
    }
    read_reference(text, from).ok()
}

/// The simple reference whose name starts at byte `start` of `text`, as its
/// start, end and node, or else where the longest name there ends.
///
/// Read as docutils' pattern reads it: the longest name first, and for each,
/// `__` before `_`; the first followed by the end-string context wins.
fn read_reference(text: &str, start: usize) -> Result<(usize, usize, InlineNode), usize> {
    let rest = &text[start..];
    let mut name_end = start;
    let mut longest = None;
    for end in group_ends(rest) {
        name_end = start + end;
        if let Some(suffix_length) = reference_suffix(&rest[end..]) {
            longest = Some((end, suffix_length));
        }
    }
    let (end, suffix_length) = longest.ok_or(name_end)?;
    let node = simple_reference_node(&rest[..end], suffix_length);
    Ok((start, start + end + suffix_length, node))
}

/// How many bytes of `after` a reference suffix takes — `__` before `_`, as
/// docutils tries them — when what follows it may end markup.
fn reference_suffix(after: &str) -> Option<usize> {
    ["__", "_"].into_iter().find_map(|suffix| {
        let rest = after.strip_prefix(suffix)?;
        rest.chars()
            .next()
            .is_none_or(can_follow_end_string)
            .then_some(suffix.len())
    })
}

/// The node a simple reference to `name` with a `suffix_length`-byte suffix
/// builds: named for `_`, anonymous for `__`.
fn simple_reference_node(name: &str, suffix_length: usize) -> InlineNode {
    if suffix_length == 2 {
        InlineNode::AnonymousReference {
            text: name.to_string(),
            span: None,
        }
    } else {
        InlineNode::Hyperlink {
            text: one_text(name.to_string()),
            target: HyperlinkTarget::Reference(TargetName::new(name)),
            span: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> InlineNode {
        InlineNode::Hyperlink {
            text: vec![InlineNode::Text(name.to_string())],
            target: HyperlinkTarget::Reference(TargetName::new(name)),
            span: None,
        }
    }

    fn anonymous(name: &str) -> InlineNode {
        InlineNode::AnonymousReference {
            text: name.to_string(),
            span: None,
        }
    }

    /// The name and kind of the first simple reference in `text`, as found
    /// from its start.
    fn first(text: &str) -> Option<InlineNode> {
        find_simple_reference(text, 0).map(|(_, _, node)| node)
    }

    #[test]
    fn test_find_simple_reference_reads_a_unicode_name() {
        // Given / When / Then
        assert_eq!(first("see größe_ here"), Some(named("größe")));
        assert_eq!(first("٣_"), Some(named("٣")));
    }

    #[test]
    fn test_find_simple_reference_reports_where_the_reference_is() {
        // Given / When / Then
        assert_eq!(
            find_simple_reference("a b foo_ c", 2),
            Some((4, 8, named("foo")))
        );
    }

    #[test]
    fn test_find_simple_reference_reads_every_joiner() {
        // Given / When / Then
        assert_eq!(first("foo_bar_"), Some(named("foo_bar")));
        assert_eq!(first("py:mod_"), Some(named("py:mod")));
        assert_eq!(first("c+1_"), Some(named("c+1")));
        assert_eq!(first("x.foo_"), Some(named("x.foo")));
    }

    #[test]
    fn test_find_simple_reference_reads_an_anonymous_reference() {
        // Given / When / Then
        assert_eq!(first("foo__"), Some(anonymous("foo")));
        assert_eq!(first("foo__."), Some(anonymous("foo")));
    }

    #[test]
    fn test_find_simple_reference_starts_only_where_markup_may_start() {
        // Given — `=`, `$`, `@` and `*` are neither openers nor delimiters
        // When / Then
        for text in ["x=foo_", "$foo_", "@foo_", "a*foo_"] {
            assert_eq!(first(text), None, "{text}");
        }
        assert_eq!(first("a/foo_"), Some(named("foo")));
        assert_eq!(first("(foo_)"), Some(named("foo")));
    }

    #[test]
    fn test_find_simple_reference_ends_only_where_markup_may_end() {
        // Given / When / Then
        for text in ["foo_=", "foo_+", "foo___", "a_b"] {
            assert_eq!(first(text), None, "{text}");
        }
        assert_eq!(first("foo_."), Some(named("foo")));
        assert_eq!(first("foo_:"), Some(named("foo")));
        assert_eq!(first("x_-_"), Some(named("x")));
    }

    #[test]
    fn test_find_simple_reference_starts_a_name_after_a_joiner_it_cannot_take() {
        // Given / When / Then
        assert_eq!(first("-x_"), Some(named("x")));
        assert_eq!(first("a--b_"), Some(named("b")));
    }

    #[test]
    fn test_find_simple_reference_takes_no_name_that_ends_in_a_joiner() {
        // Given — the issue's case: `\b` once made `-` a name here
        // When / Then
        for text in ["𐬀-_", "a-b-_", "a__b_"] {
            assert_eq!(first(text), None, "{text}");
        }
    }

    #[test]
    fn test_find_simple_reference_takes_no_mark_or_connector_into_a_name() {
        // Given / When / Then
        for text in ["cafe\u{301}_ x", "x‿y_", "\u{939}\u{93e}_"] {
            assert_eq!(first(text), None, "{text:?}");
        }
    }

    #[test]
    fn test_find_simple_reference_takes_no_escaped_suffix() {
        // Given — `foo\_` as the scan holds it, escaped to a marker
        // When / Then
        assert_eq!(first("foo\u{0}_"), None);
        assert_eq!(first("\u{0}foo_"), None);
        assert_eq!(first("foo_\u{0} bar"), Some(named("foo")));
    }

    #[test]
    fn test_find_simple_reference_finds_one_after_a_long_name_that_is_none() {
        // Given — thousands of groups no suffix ends, then a reference
        let text = format!("{} ok_", "a-".repeat(5000));

        // When / Then
        assert_eq!(first(&text), Some(named("ok")));
    }

    #[test]
    fn test_reference_suffix_prefers_the_anonymous_suffix() {
        // Given / When / Then
        assert_eq!(reference_suffix("__ x"), Some(2));
        assert_eq!(reference_suffix("_ x"), Some(1));
        assert_eq!(reference_suffix("_"), Some(1));
        assert_eq!(reference_suffix("_x"), None);
        assert_eq!(reference_suffix("x"), None);
    }

    #[test]
    fn test_simple_reference_node_builds_by_suffix() {
        // Given / When / Then
        assert_eq!(simple_reference_node("name", 1), named("name"));
        assert_eq!(
            simple_reference_node("anon_name", 2),
            anonymous("anon_name")
        );
    }

    #[test]
    fn test_find_simple_reference_reads_from_as_a_text_start() {
        // Given — a name right after an asterisk the scan resumed after
        let text = "*foo_";

        // When / Then
        assert_eq!(find_simple_reference(text, 0), None);
        assert_eq!(find_simple_reference(text, 1), Some((1, 5, named("foo"))));
    }

    #[test]
    fn test_simple_reference_at_reads_only_a_reference_right_there() {
        // Given / When / Then
        assert_eq!(simple_reference_at("*foo_", 1), Some((1, 5, named("foo"))));
        assert_eq!(simple_reference_at("* foo_", 1), None);
        assert_eq!(simple_reference_at("*foo bar_", 1), None);
    }

    #[test]
    fn test_read_reference_reports_where_a_name_that_is_none_ends() {
        // Given / When / Then
        assert_eq!(read_reference("a foo.bar x", 2), Err(9));
        assert_eq!(read_reference("a foo_ x", 2), Ok((2, 6, named("foo"))));
    }
}
