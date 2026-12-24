//! Emphasis / strong / inline-literal / inline-target / substitution
//! recognition: finding where a `*`, `**`, ``` `` ```, `` _` `` or `|` span
//! may validly open and close, per docutils' start-string and end-string
//! context rules. Interpreted text
//! opens here under the same rules too, but what may follow its closing
//! backquote is [`super::interpreted`]'s to read.
//!
//! As in docutils, the leftmost start-string decides: one that is quoted
//! stays text, and one that no end-string closes is refused, rather than
//! either being skipped for a later one that does close. The scan then
//! resumes right after it.

use std::ops::Range;

use rinx_ast::{InlineNode, Named, RoleRefusal, StartString, TargetName};

use super::escapes::{is_escaped_at, unescape};
use super::interpreted::{
    Trailer, find_interpreted_closes, follows_prefix_role, refused, try_match_interpreted,
};
use super::punctuation::{can_follow_end_string, match_chars, may_open_markup_at};

/// Returns every byte position in `text` where `marker` occurs and could
/// validly serve as a *closing* marker for some inline-markup span: not
/// preceded by whitespace, followed by whitespace/allowed punctuation (or end
/// of text), and (unless `is_literal`) not itself escaped by a preceding
/// backslash.
///
/// Whether an occurrence of `marker` is valid as a closing marker depends
/// only on the text around that occurrence, never on where a candidate
/// opening marker started searching from. Computing this table once per
/// `marker` and paragraph (see [`Closes`]) instead of rescanning it from
/// scratch for every candidate opening marker is what keeps inline-markup
/// parsing from being quadratic in input size.
fn find_valid_close_positions(text: &str, marker: &str, is_literal: bool) -> Vec<usize> {
    let marker_len = marker.len();
    let mut positions = Vec::new();
    let mut search_pos = 0;

    while let Some(rel_pos) = text[search_pos..].find(marker) {
        let abs_pos = search_pos + rel_pos;

        // End context check
        let last_inner = text[..abs_pos].chars().next_back();
        if last_inner.is_some_and(char::is_whitespace) {
            search_pos = abs_pos + 1;
            continue;
        }

        // Check character after end marker.
        let after_end = abs_pos + marker_len;
        if after_end < text.len() {
            let next_char = text[after_end..].chars().next().unwrap();
            if !can_follow_end_string(next_char) {
                search_pos = abs_pos + 1;
                continue;
            }
        }

        // An escaped end marker closes nothing. Literals are exempt, mirroring
        // docutils using `non_whitespace_before` for them where emphasis and
        // strong use `non_whitespace_escape_before`.
        if !is_literal && is_escaped_at(text, abs_pos) {
            search_pos = abs_pos + 1;
            continue;
        }

        positions.push(abs_pos);
        search_pos = abs_pos + 1;
    }

    positions
}

/// What [`find_inline_markup`] found: a finished node, interpreted text
/// whose role only the caller, holding the parse context, can apply, or a
/// start-string that stays text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InlineMarkup {
    Node(InlineNode),
    /// Text in backquotes with no role before it: the byte offsets between
    /// the backquotes, and the role written after them if there was one.
    Interpreted {
        body: Range<usize>,
        suffix_role: Option<String>,
    },
    /// A start-string docutils reads as text — quoted, or a construct this
    /// build does not read: the scan resumes after it, and the text runs on.
    Text,
}

/// How a start-string's surroundings let it open markup — see
/// [`read_start_string`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartContext {
    /// It opens markup, if an end-string closes it.
    Opens,
    /// It is quoted, and stays text: docutils' rule 5.
    Quoted,
}

/// How the `marker_len`-byte start-string at `start_pos` of `text` may open
/// markup, or `None` when it is no start-string at all: not at the start of
/// the text or after a character docutils allows there, or followed by
/// whitespace.
///
/// docutils' `quoted_start`: one between an opener and its matching closer,
/// as `(*)`, or at the end of the text — anywhere but at its start — is
/// quoted.
///
/// Here and below, a scan that resumed at byte `from` of `text` sees nothing
/// before it: as docutils, which goes on with the rest of the string, the
/// scan reads the position it resumed at as the start of the text.
pub(super) fn read_start_string(
    text: &str,
    from: usize,
    start_pos: usize,
    marker_len: usize,
) -> Option<StartContext> {
    let seen = &text[from..];
    let start_pos = start_pos - from;
    if !may_open_markup_at(seen, start_pos) {
        return None;
    }
    let after = seen.get(start_pos + marker_len..)?.chars().next();
    if after.is_some_and(char::is_whitespace) {
        return None;
    }
    let Some(before) = seen[..start_pos].chars().next_back() else {
        return Some(StartContext::Opens);
    };
    let quoted = after.is_none_or(|after| match_chars(before, after));
    Some(if quoted {
        StartContext::Quoted
    } else {
        StartContext::Opens
    })
}

/// The start-string `rest` begins with and its length in bytes, or `None`
/// when it begins with none. Longest first, as docutils' pattern tries them;
/// a `|` right before another is none, so the `||` of `a ||b` is text.
fn start_string_at(rest: &str) -> Option<(StartString, usize)> {
    if rest.starts_with("||") {
        return None;
    }
    [
        ("``", StartString::Literal),
        ("`", StartString::Interpreted),
        ("_`", StartString::InternalTarget),
        ("**", StartString::Strong),
        ("*", StartString::Emphasis),
        ("|", StartString::Substitution),
    ]
    .into_iter()
    .find_map(|(marker, start_string)| {
        rest.starts_with(marker)
            .then_some((start_string, marker.len()))
    })
}

/// Every place in a paragraph an end-string could be.
///
/// Whether one can depends only on the text around it, never on where the
/// start-string it might close is, nor on where the scan resumed: an
/// end-string follows at least one character of content. So the table is
/// computed once per paragraph, and every start-string the scan tries looks
/// its close up here — what keeps the scan from being quadratic in a
/// paragraph full of start-strings that never close.
pub(super) struct Closes {
    literal: Vec<usize>,
    strong: Vec<usize>,
    emphasis: Vec<usize>,
    /// A backquote with nothing after it but the end-string context, unlike
    /// [`Self::interpreted`]'s.
    target: Vec<usize>,
    /// A `|`, `|_` and `|__`: a substitution reference, and one that is
    /// also a hyperlink reference.
    substitution: [Vec<usize>; 3],
    interpreted: Vec<(usize, Trailer, usize)>,
}

impl Closes {
    pub(super) fn find(text: &str) -> Self {
        Self {
            literal: find_valid_close_positions(text, "``", true),
            strong: find_valid_close_positions(text, "**", false),
            emphasis: find_valid_close_positions(text, "*", false),
            target: find_valid_close_positions(text, "`", false),
            substitution: ["|", "|_", "|__"]
                .map(|marker| find_valid_close_positions(text, marker, false)),
            interpreted: find_interpreted_closes(text),
        }
    }

    /// Every backquote that closes interpreted text or a phrase reference —
    /// see [`find_interpreted_closes`].
    pub(super) fn interpreted(&self) -> &[(usize, Trailer, usize)] {
        &self.interpreted
    }
}

/// The earliest construct, or start-string read as text or refused, in
/// `text` at or after `from`, where the scan resumed: its start and end byte
/// offsets in `text` and what it is.
pub(super) fn find_inline_markup(
    text: &str,
    from: usize,
    closes: &Closes,
) -> Option<(usize, usize, InlineMarkup)> {
    text[from..]
        .char_indices()
        .find_map(|(i, _)| inline_markup_at(text, from, from + i, closes))
}

/// The construct, or start-string read as text or refused, starting at byte
/// `i` of `text`, as its end and what it is; `None` when none starts there.
///
/// As in docutils, a start-string decides alone: one that no end-string
/// closes is refused, rather than skipped for a later one that does close.
pub(super) fn inline_markup_at(
    text: &str,
    from: usize,
    i: usize,
    closes: &Closes,
) -> Option<(usize, usize, InlineMarkup)> {
    // An escaped character never opens markup.
    if is_escaped_at(&text[from..], i - from) {
        return None;
    }
    let (start_string, marker_len) = start_string_at(&text[i..])?;
    // A role's backquote is read in the role's own context, which the role
    // table has asked, and is never quoted.
    let context = read_start_string(text, from, i, marker_len);
    let context = if start_string == StartString::Interpreted && follows_prefix_role(text, from, i)
    {
        context.map(|_| StartContext::Opens)
    } else {
        context
    };
    match context? {
        StartContext::Quoted => return Some((i, i + marker_len, InlineMarkup::Text)),
        StartContext::Opens => {}
    }
    let found = match start_string {
        StartString::Literal => try_match_inline(text, from, i, 2, &closes.literal)
            .map(|(close, content)| (close + 2, InlineMarkup::Node(InlineNode::Literal(content)))),
        StartString::Strong => {
            try_match_inline(text, from, i, 2, &closes.strong).map(|(close, content)| {
                (
                    close + 2,
                    InlineMarkup::Node(InlineNode::Strong(one_text(content))),
                )
            })
        }
        StartString::Emphasis => {
            try_match_inline(text, from, i, 1, &closes.emphasis).map(|(close, content)| {
                (
                    close + 1,
                    InlineMarkup::Node(InlineNode::Emphasis(one_text(content))),
                )
            })
        }
        StartString::InternalTarget => try_match_inline(text, from, i, 2, &closes.target)
            .map(|(close, content)| (close + 1, InlineMarkup::Node(internal_target(content)))),
        StartString::Substitution => match_substitution(text, from, i, &closes.substitution),
        StartString::Interpreted => match try_match_interpreted(text, from, i, &closes.interpreted)
        {
            Some(found) => Some(found),
            // Closed, but after a role: the role table reads that.
            None if closes_interpreted_text(text, i, &closes.interpreted) => return None,
            None => None,
        },
    };
    let (end, markup) = found.unwrap_or_else(|| {
        let marker = &text[i..i + marker_len];
        let node = refused(marker, RoleRefusal::UnclosedStartString(start_string));
        (i + marker_len, InlineMarkup::Node(node))
    });
    Some((i, end, markup))
}

/// `text` as the content of emphasis or of a link, in which reStructuredText
/// reads no further markup: one text, even an empty one.
pub(super) fn one_text(text: String) -> Vec<InlineNode> {
    vec![InlineNode::Text(text)]
}

/// The inline internal target with `text` between its backquotes, still
/// escaped as the scan holds it, its name's characters not recorded yet.
///
/// Its name is read before smart typography, which docutils applies long
/// after it named the target.
fn internal_target(text: String) -> InlineNode {
    InlineNode::InternalTarget {
        name: Named::unplaced(TargetName::new(&unescape(&text))),
        text,
    }
}

/// The substitution reference opening with the `|` at `start_pos`, as its
/// end byte offset and what it is, or `None` when no `|` closes it.
///
/// The captured name is a lookup key, not prose, so smart typography leaves it
/// alone. A close followed
/// by `_` or `__` makes it a hyperlink reference as well, which this build
/// does not read: that stays text, rather than its start-string being
/// refused as unclosed.
fn match_substitution(
    text: &str,
    from: usize,
    start_pos: usize,
    closes: &[Vec<usize>; 3],
) -> Option<(usize, InlineMarkup)> {
    let search_pos = opening_search_start(text, from, start_pos, 1)?;
    let (close, underscores) = closes
        .iter()
        .enumerate()
        .filter_map(|(underscores, positions)| {
            let index = positions.partition_point(|&p| p < search_pos);
            positions.get(index).map(|&close| (close, underscores))
        })
        .min_by_key(|&(close, underscores)| (close, std::cmp::Reverse(underscores)))?;
    if underscores > 0 {
        return Some((close + 1 + underscores, InlineMarkup::Text));
    }
    let name = text[start_pos + 1..close].to_string();
    let node = InlineNode::SubstitutionReference { name, span: None };
    Some((close + 1, InlineMarkup::Node(node)))
}

/// Whether some backquote closes the interpreted text or phrase reference
/// the backquote at `start_pos` opens — whatever follows that backquote.
fn closes_interpreted_text(
    text: &str,
    start_pos: usize,
    closes: &[(usize, Trailer, usize)],
) -> bool {
    let after = start_pos + 1;
    let Some(first_inner) = text[after..].chars().next() else {
        return false;
    };
    let search_pos = after + first_inner.len_utf8();
    closes
        .last()
        .is_some_and(|(close, _, _)| *close >= search_pos)
}

/// The construct the `marker_len`-byte start-string at `start_pos` opens, as
/// where its end-string — the first of `close_positions` that can close it —
/// starts and the content between the two; `None` when nothing closes it.
fn try_match_inline(
    text: &str,
    from: usize,
    start_pos: usize,
    marker_len: usize,
    close_positions: &[usize],
) -> Option<(usize, String)> {
    let search_pos = opening_search_start(text, from, start_pos, marker_len)?;
    let after_start = start_pos + marker_len;
    let idx = close_positions.partition_point(|&p| p < after_start);
    // As in docutils, an end-string right after the start-string closes
    // nothing, and no later one is looked for: `****.**` is unclosed.
    let &abs_end_pos = close_positions.get(idx)?;
    if abs_end_pos < search_pos {
        return None;
    }
    let content = text[start_pos + marker_len..abs_end_pos].to_string();

    Some((abs_end_pos, content))
}

/// Where the search for a closing marker starts, when the `marker_len`-byte
/// marker at `start_pos` opens markup — see [`read_start_string`] — and has
/// a character after it.
///
/// The search starts *after* that first inner character, so any close found
/// from there yields non-empty content — no separate empty-content check is
/// needed.
pub(super) fn opening_search_start(
    text: &str,
    from: usize,
    start_pos: usize,
    marker_len: usize,
) -> Option<usize> {
    if read_start_string(text, from, start_pos, marker_len) != Some(StartContext::Opens) {
        return None;
    }
    let after_start = start_pos + marker_len;
    let first_inner = text.get(after_start..)?.chars().next()?;
    Some(after_start + first_inner.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Escapes `raw` the way [`crate::inline::text::parse_inline_text`] does
    /// before any of the helpers below see it, so a unit test exercises the
    /// form those helpers are actually handed rather than a raw backslash
    /// they never meet.
    fn escaped(raw: &str) -> String {
        crate::inline::escapes::EscapedText::new(raw)
            .as_str()
            .to_string()
    }

    #[test]
    fn test_opening_search_start_skips_the_first_inner_character() {
        // Given / When / Then
        assert_eq!(opening_search_start("a *πx*", 0, 2, 1), Some(5));
    }

    #[test]
    fn test_opening_search_start_refuses_a_marker_that_opens_nothing() {
        // Given / When / Then — inside a word, before a space, at the end
        assert_eq!(opening_search_start("a*x*", 0, 1, 1), None);
        assert_eq!(opening_search_start("* x", 0, 0, 1), None);
        assert_eq!(opening_search_start("x *", 0, 2, 1), None);
    }

    #[test]
    fn test_find_inline_markup_reports_bare_interpreted_text() {
        // Given / When
        let found = find_inline_markup("a `b` *c*", 0, &Closes::find("a `b` *c*"));

        // Then
        assert_eq!(
            found,
            Some((
                2,
                5,
                InlineMarkup::Interpreted {
                    body: 3..4,
                    suffix_role: None
                }
            ))
        );
    }

    #[test]
    fn test_find_inline_markup_prefers_a_literal_to_interpreted_text() {
        // Given / When
        let found = find_inline_markup("``b``", 0, &Closes::find("``b``"));

        // Then
        assert_eq!(
            found,
            Some((
                0,
                5,
                InlineMarkup::Node(InlineNode::Literal("b".to_string()))
            ))
        );
    }

    #[test]
    fn test_try_match_inline_multibyte_first_inner() {
        // Given
        let input = "*π*";
        let close_positions = find_valid_close_positions(input, "*", false);
        // When
        let res = try_match_inline(input, 0, 0, 1, &close_positions);
        // Then
        assert_eq!(res, Some((3, "π".to_string())));
    }
    #[test]
    fn test_try_match_inline_rejects_space_after_open_marker() {
        // Given: space immediately after marker is not valid markup
        let input = "* not emphasis *";
        let close_positions = find_valid_close_positions(input, "*", false);
        // When
        let res = try_match_inline(input, 0, 0, 1, &close_positions);
        // Then
        assert_eq!(res, None);
    }
    #[test]
    fn test_try_match_inline_requires_valid_end_boundary() {
        // Given: no valid end boundary
        let input = "*nospace*x";
        let close_positions = find_valid_close_positions(input, "*", false);
        // When
        let res = try_match_inline(input, 0, 0, 1, &close_positions);
        // Then
        assert_eq!(res, None);
    }
    #[test]
    fn test_find_valid_close_positions_finds_marker_with_valid_boundaries() {
        // Given: a lone valid "*" close candidate, not preceded by whitespace,
        // followed by whitespace
        let input = "*word* rest";
        // When
        let positions = find_valid_close_positions(input, "*", false);
        // Then
        assert_eq!(positions, vec![5]);
    }
    #[test]
    fn test_find_valid_close_positions_rejects_marker_preceded_by_whitespace() {
        // Given: the marker is preceded by a space, so it can't close content
        let input = "*word * rest*";
        // When
        let positions = find_valid_close_positions(input, "*", false);
        // Then: only the final "*" (preceded by "t") qualifies
        assert_eq!(positions, vec![12]);
    }
    #[test]
    fn test_find_valid_close_positions_rejects_marker_followed_by_disallowed_char() {
        // Given: the marker is immediately followed by a word character
        let input = "*word*x more *word* here";
        // When
        let positions = find_valid_close_positions(input, "*", false);
        // Then: only the second "*word*" pair's closer qualifies
        assert_eq!(positions, vec![18]);
    }
    #[test]
    fn test_find_valid_close_positions_rejects_escaped_marker_unless_literal() {
        // Given: an escaped "*" shouldn't count as a valid closer for
        // emphasis, but escaping is irrelevant for inline literals
        let input = &escaped(r"word\* more");
        // When
        let emphasis_positions = find_valid_close_positions(input, "*", false);
        let literal_positions = find_valid_close_positions(input, "*", true);
        // Then
        assert_eq!(emphasis_positions, Vec::<usize>::new());
        assert_eq!(literal_positions, vec![5]);
    }

    #[test]
    fn test_read_start_string_opens_at_the_start_or_after_allowed_context() {
        // Given / When / Then
        assert_eq!(read_start_string("*x", 0, 0, 1), Some(StartContext::Opens));
        assert_eq!(
            read_start_string("a (*x", 0, 3, 1),
            Some(StartContext::Opens)
        );
        assert_eq!(read_start_string("**", 0, 0, 2), Some(StartContext::Opens));
    }

    #[test]
    fn test_read_start_string_refuses_what_is_no_start_string() {
        // Given / When / Then — inside a word, before a space
        assert_eq!(read_start_string("a*x", 0, 1, 1), None);
        assert_eq!(read_start_string("a * x", 0, 2, 1), None);
    }

    #[test]
    fn test_read_start_string_quotes_one_between_a_matching_pair() {
        // Given / When / Then
        assert_eq!(
            read_start_string("a (*) b", 0, 3, 1),
            Some(StartContext::Quoted)
        );
        assert_eq!(
            read_start_string("\"``\"", 0, 1, 2),
            Some(StartContext::Quoted)
        );
        assert_eq!(
            read_start_string("a (*] b", 0, 3, 1),
            Some(StartContext::Opens)
        );
    }

    #[test]
    fn test_read_start_string_quotes_one_at_the_end_but_not_the_start() {
        // Given / When / Then
        assert_eq!(
            read_start_string("a *", 0, 2, 1),
            Some(StartContext::Quoted)
        );
    }

    #[test]
    fn test_start_string_at_prefers_the_longer_marker() {
        // Given / When / Then
        assert_eq!(start_string_at("``x"), Some((StartString::Literal, 2)));
        assert_eq!(start_string_at("`x"), Some((StartString::Interpreted, 1)));
        assert_eq!(start_string_at("**x"), Some((StartString::Strong, 2)));
        assert_eq!(start_string_at("*x"), Some((StartString::Emphasis, 1)));
        assert_eq!(start_string_at("|x"), Some((StartString::Substitution, 1)));
        assert_eq!(
            start_string_at("_`x"),
            Some((StartString::InternalTarget, 2))
        );
        assert_eq!(start_string_at("x*"), None);
        assert_eq!(start_string_at("_x"), None);
    }

    #[test]
    fn test_find_inline_markup_refuses_the_leftmost_unclosed_start_string() {
        // Given — a later emphasis would close, but the strong one is first
        let found = find_inline_markup("a **b *c*", 0, &Closes::find("a **b *c*"));

        // Then
        assert_eq!(
            found,
            Some((
                2,
                4,
                InlineMarkup::Node(InlineNode::RefusedRole {
                    text: "**".to_string(),
                    refusal: RoleRefusal::UnclosedStartString(StartString::Strong),
                    span: None,
                })
            ))
        );
    }

    #[test]
    fn test_find_inline_markup_reads_a_quoted_start_string_as_text() {
        // Given / When / Then
        assert_eq!(
            find_inline_markup("a (*) *b*", 0, &Closes::find("a (*) *b*")),
            Some((3, 4, InlineMarkup::Text))
        );
    }

    #[test]
    fn test_find_inline_markup_refuses_the_backquote_of_an_unclosed_role() {
        // Given / When
        let found = find_inline_markup(":r:`x", 0, &Closes::find(":r:`x"));

        // Then
        assert!(
            matches!(
                found,
                Some((3, 4, InlineMarkup::Node(InlineNode::RefusedRole { .. })))
            ),
            "{found:?}"
        );
    }

    #[test]
    fn test_find_inline_markup_leaves_a_closed_role_alone() {
        // Given / When / Then — the role table reads it
        assert_eq!(
            find_inline_markup(":r:`x`", 0, &Closes::find(":r:`x`")),
            None
        );
    }

    #[test]
    fn test_match_substitution_reads_a_reference() {
        // Given
        let text = "|a| b";
        let closes = Closes::find(text);

        // When
        let found = match_substitution(text, 0, 0, &closes.substitution);

        // Then
        assert_eq!(
            found,
            Some((
                3,
                InlineMarkup::Node(InlineNode::SubstitutionReference {
                    name: "a".to_string(),
                    span: None
                })
            ))
        );
    }

    #[test]
    fn test_match_substitution_reads_one_with_a_link_as_text() {
        // Given
        let text = "|a|__ b";
        let closes = Closes::find(text);

        // When / Then
        assert_eq!(
            match_substitution(text, 0, 0, &closes.substitution),
            Some((5, InlineMarkup::Text))
        );
    }

    #[test]
    fn test_match_substitution_finds_nothing_without_a_close() {
        // Given
        let text = "|a b";
        let closes = Closes::find(text);

        // When / Then
        assert_eq!(match_substitution(text, 0, 0, &closes.substitution), None);
    }

    #[test]
    fn test_closes_interpreted_text_looks_past_the_first_inner_character() {
        // Given / When / Then
        let closes = find_interpreted_closes("`x`_");
        assert!(closes_interpreted_text("`x`_", 0, &closes));
        let closes = find_interpreted_closes("`` x");
        assert!(!closes_interpreted_text("`` x", 0, &closes));
        assert!(!closes_interpreted_text("`", 0, &[]));
    }

    #[test]
    fn test_closes_find_every_kind_of_close() {
        // Given / When
        let closes = Closes::find("*a* **b** ``c`` |d|_ `e`");

        // Then
        assert_eq!(closes.emphasis, vec![2, 8]);
        assert_eq!(closes.strong, vec![7]);
        assert_eq!(closes.literal, vec![13]);
        assert_eq!(closes.substitution, [vec![], vec![18], vec![]]);
        let interpreted: Vec<usize> = closes.interpreted.iter().map(|close| close.0).collect();
        assert_eq!(interpreted, vec![14, 23]);
    }

    #[test]
    fn test_inline_markup_at_reads_only_what_starts_there() {
        // Given
        let text = "a *b* *c";
        let closes = Closes::find(text);

        // When / Then
        assert_eq!(inline_markup_at(text, 0, 0, &closes), None);
        assert_eq!(
            inline_markup_at(text, 0, 2, &closes),
            Some((
                2,
                5,
                InlineMarkup::Node(InlineNode::Emphasis(vec![InlineNode::Text(
                    "b".to_string()
                )]))
            ))
        );
        assert!(matches!(
            inline_markup_at(text, 0, 6, &closes),
            Some((6, 7, InlineMarkup::Node(InlineNode::RefusedRole { .. })))
        ));
    }

    #[test]
    fn test_find_inline_markup_reads_from_as_a_text_start() {
        // Given — an emphasis right after a word, where the scan resumed
        let text = "word*x*";
        let closes = Closes::find(text);

        // When / Then
        assert_eq!(find_inline_markup(text, 0, &closes), None);
        assert_eq!(
            find_inline_markup(text, 4, &closes),
            Some((
                4,
                7,
                InlineMarkup::Node(InlineNode::Emphasis(vec![InlineNode::Text(
                    "x".to_string()
                )]))
            ))
        );
    }

    #[test]
    fn test_read_start_string_never_quotes_one_where_the_scan_resumed() {
        // Given / When / Then
        assert_eq!(read_start_string("(*)", 1, 1, 1), Some(StartContext::Opens));
    }

    #[test]
    fn test_internal_target_is_named_by_its_unescaped_text() {
        // When
        let node = internal_target(escaped(r"A \*Spot"));

        // Then — the text keeps its escape marker for the scan to strip
        assert_eq!(
            node,
            InlineNode::InternalTarget {
                text: escaped(r"A \*Spot"),
                name: Named::unplaced(TargetName::new("a *spot")),
            }
        );
    }

    #[test]
    fn test_find_inline_markup_ends_an_inline_target_at_its_backquote() {
        // Given — a backquote before the suffix of a reference closes none
        for (text, found_end) in [("a _`b c` d", 8), ("a _`b`_ c` d", 10)] {
            // When
            let found = find_inline_markup(text, 0, &Closes::find(text));

            // Then
            let Some((start, end, InlineMarkup::Node(InlineNode::InternalTarget { .. }))) = found
            else {
                panic!("{text}: {found:?}");
            };
            assert_eq!((start, end), (2, found_end), "{text}");
        }
    }

    #[test]
    fn test_one_text_holds_a_text_even_when_it_is_empty() {
        // Given / When / Then
        for text in ["a *b*", ""] {
            assert_eq!(
                one_text(text.to_string()),
                [InlineNode::Text(text.to_string())]
            );
        }
    }
}
