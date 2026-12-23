//! Interpreted text written without a role before it: a bare `` `text` ``,
//! read as the default role, and `` `text`:role: ``, the role written after.
//!
//! Neither form gets a regex or a handler of its own. A role written in either
//! place is rewritten to the ``:role:`text` `` the role table already reads,
//! and built by the handler that spelling reaches — so `` `x` `` under
//! `.. default-role:: py:func` is exactly ``:py:func:`x` ``, and a default role
//! can be any role this build knows, including a schema's or one a
//! `.. role::` defined, without a list of its own to drift from that table.
//!
//! Which backquote closes interpreted text is decided here for every form of
//! it: a role written before the text and a phrase reference close where bare
//! text does.

use rinx_ast::{Domain, InlineNode, RoleRefusal};

use super::dispatch::{handle_inline_match, is_of_another_domain};
use super::escapes::{MARKER, is_escaped_at};
use super::markup::{InlineMarkup, opening_search_start};
use super::phrase_reference::{ReferenceSuffix, phrase_reference};
use super::punctuation::{can_follow_end_string, may_open_markup_at};
use super::regexes::{ROLES, scan_patterns};
use super::roles::custom::handle_custom_role_match;
use super::roles::entity::handle_entity_role_match;
use super::roles::title_reference::title_reference_node;
use super::simple_name::{group_ends, group_starts_before};
use super::unknown_role::refused_unknown_role;
use crate::context::ParseCtx;

/// A role written right after a closing backquote, at the start of `after`:
/// its name and the bytes `:name:` takes, or `None` when none is.
///
/// A role name is docutils' simple name, read as docutils' pattern reads it:
/// the longest name a colon closes.
fn read_suffix_role(after: &str) -> Option<(&str, usize)> {
    let name = after.strip_prefix(':')?;
    let length = group_ends(name)
        .filter(|&end| name[end..].starts_with(':'))
        .last()?;
    Some((&name[..length], length + 2))
}

/// Where the role ending `before` starts, at its leading colon, when `before`
/// ends with a ``:name:`` role, as a backquote written after it would make
/// ``:name:`text` `` — the leftmost colon that opens one.
pub(super) fn prefix_role_start(before: &str) -> Option<usize> {
    let name = before.strip_suffix(':')?;
    group_starts_before(name)
        .filter(|&start| name[..start].ends_with(':'))
        .last()
        .map(|start| start - 1)
}

/// What follows a closing backquote — see [`read_trailer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Trailer {
    /// Nothing: the end-string context follows right away.
    None,
    /// `:role:`, the role written after the text.
    Role(String),
    /// `_` or `__`: the backquotes are a hyperlink reference's.
    Reference(ReferenceSuffix),
    /// A role and then `_` or `__`, which cannot both apply.
    RoleAndReference,
}

/// What follows a closing backquote at the start of `after`, and how many
/// bytes of it belong to the construct — or `None` when no reading of it ends
/// where docutils' end-string context allows.
///
/// Longest reading first, as docutils' pattern tries it: a role that is not
/// followed by the end-string context (``:sub:y``) is no role, and the
/// backquote may still close bare text, since a colon may follow one.
pub(super) fn read_trailer(after: &str) -> Option<(Trailer, usize)> {
    let mut readings = Vec::with_capacity(5);
    if let Some((role, role_end)) = read_suffix_role(after) {
        for underscores in (1..=leading_underscores(&after[role_end..])).rev() {
            readings.push((Trailer::RoleAndReference, role_end + underscores));
        }
        readings.push((Trailer::Role(role.to_string()), role_end));
    }
    for underscores in (1..=leading_underscores(after)).rev() {
        let suffix = if underscores == 1 {
            ReferenceSuffix::Named
        } else {
            ReferenceSuffix::Anonymous
        };
        readings.push((Trailer::Reference(suffix), underscores));
    }
    readings.push((Trailer::None, 0));
    readings
        .into_iter()
        .find(|(_, length)| ends_markup(&after[*length..]))
}

/// How many of a reference suffix's underscores `text` starts with: two at
/// most, since `__` is the longest suffix there is.
fn leading_underscores(text: &str) -> usize {
    text.bytes().take(2).take_while(|&b| b == b'_').count()
}

/// Whether markup may end right before `rest`: at the end of the text, or
/// before a character docutils' end-string context allows.
fn ends_markup(rest: &str) -> bool {
    rest.chars().next().is_none_or(can_follow_end_string)
}

/// Whether interpreted text may end right after `before`: not after
/// whitespace, unless that is escaped, nor after an escape, which would make
/// the backquote text.
fn ends_interpreted_text(before: &str) -> bool {
    let mut chars = before.char_indices().rev();
    chars.next().is_some_and(|(position, last)| {
        !(last == MARKER || last.is_whitespace()) || is_escaped_at(before, position)
    })
}

/// Every backquote in `text` that could close interpreted text, with what
/// follows it: written where [`ends_interpreted_text`] lets it end, and
/// followed by something [`read_trailer`] accepts.
///
/// Computed once per scan, as [`super::markup`] does for its markers, so a
/// failed opener never rescans the text.
pub(super) fn find_interpreted_closes(text: &str) -> Vec<(usize, Trailer, usize)> {
    text.match_indices('`')
        .map(|(position, _)| position)
        .filter(|&position| ends_interpreted_text(&text[..position]))
        .filter_map(|position| {
            read_trailer(&text[position + 1..]).map(|(trailer, length)| (position, trailer, length))
        })
        .collect()
}

/// The first of `closes` at or after byte `position`.
fn first_close(
    closes: &[(usize, Trailer, usize)],
    position: usize,
) -> Option<&(usize, Trailer, usize)> {
    closes.get(closes.partition_point(|(close, _, _)| *close < position))
}

/// Whether the backquote ending `text` at byte `after`, a role's, opens the
/// role's text: not before whitespace, nor before another backquote, which
/// would make both an inline literal's.
pub(super) fn opens_role_text(text: &str, after: usize) -> bool {
    text[after..]
        .chars()
        .next()
        .is_some_and(|c| c != '`' && !c.is_whitespace())
}

/// Where the role whose text starts at byte `after` of `text` — see
/// [`opens_role_text`] — ends, and why it is refused when what is written
/// after its closing backquote is something a role cannot also have: docutils
/// allows a role in one place only, and a role and a link not at all. `None`
/// when no backquote closes it.
pub(super) fn read_role_text(
    text: &str,
    after: usize,
    closes: &[(usize, Trailer, usize)],
) -> Option<(usize, Option<RoleRefusal>)> {
    let first_inner = text[after..].chars().next()?;
    let (close, trailer, length) = first_close(closes, after + first_inner.len_utf8())?;
    let refusal = match trailer {
        Trailer::None => None,
        Trailer::Role(_) => Some(RoleRefusal::MultipleRoles),
        Trailer::Reference(_) | Trailer::RoleAndReference => Some(RoleRefusal::RoleAndReference),
    };
    Some((close + 1 + length, refusal))
}

/// Interpreted text or a phrase reference opening with the backquote at
/// `start_pos`, as the end byte offset and what was found, or `None` when it
/// opens none. The scan resumed at `from` (see
/// [`super::markup::read_start_string`]).
///
/// None when a role is written right before the backquote: the role table
/// reads that, a role this build does not know included. A role together
/// with a reference is refused here, so the text is reported rather than
/// half-read.
pub(super) fn try_match_interpreted(
    text: &str,
    from: usize,
    start_pos: usize,
    closes: &[(usize, Trailer, usize)],
) -> Option<(usize, InlineMarkup)> {
    if follows_prefix_role(text, from, start_pos) {
        return None;
    }
    let search_pos = opening_search_start(text, from, start_pos, 1)?;
    let (close, trailer, length) = first_close(closes, search_pos)?;
    let body = text[start_pos + 1..*close].to_string();
    let end = close + 1 + length;
    let markup = match trailer {
        Trailer::None => InlineMarkup::Interpreted {
            body,
            suffix_role: None,
        },
        Trailer::Role(role) => InlineMarkup::Interpreted {
            body,
            suffix_role: Some(role.clone()),
        },
        Trailer::Reference(suffix) => InlineMarkup::Node(phrase_reference(&body, *suffix)),
        Trailer::RoleAndReference => InlineMarkup::Node(refused(
            &text[start_pos..end],
            RoleRefusal::RoleAndReference,
        )),
    };
    Some((end, markup))
}

/// Whether the backquote at `position` is the one after a ``:name:`` role,
/// itself written where markup may start, in the text the scan sees from
/// `from` on.
pub(super) fn follows_prefix_role(text: &str, from: usize, position: usize) -> bool {
    let seen = &text[from..];
    prefix_role_start(&seen[..position - from]).is_some_and(|start| may_open_markup_at(seen, start))
}

/// Whether the text from `from` up to the backquote at `position` is a whole
/// ``:name:`` role: one only a scan that resumed at `from` sees, when what
/// precedes it is glued to it. Never one when the scan is past `position`.
pub(super) fn is_prefix_role(text: &str, from: usize, position: usize) -> bool {
    text.get(from..position).and_then(prefix_role_start) == Some(0)
}

/// Markup the scan refused, as the source text it is shown as.
pub(super) fn refused(source: &str, refusal: RoleRefusal) -> InlineNode {
    InlineNode::RefusedRole {
        text: source.to_string(),
        refusal,
        span: None,
    }
}

/// Builds the node for interpreted text whose `body` was written between
/// backquotes, with `suffix_role` after them if one was. `source` is the
/// whole construct as written, which is what a role this build does not know
/// is refused and shown as — as for one written before the text — unless the
/// library ignores it, when `body` is shown as plain text.
pub(super) fn handle_interpreted_text(
    source: &str,
    body: &str,
    suffix_role: Option<&str>,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    let default_role = ctx.default_role();
    let Some(role) = suffix_role.or_else(|| default_role.role_name()) else {
        return title_reference_node(body);
    };
    dispatch_as_role(role, body, default_domain, ctx)
        .or_else(|| {
            ctx.ignores_role(role)
                .then(|| InlineNode::Text(body.to_string()))
        })
        .unwrap_or_else(|| refused_unknown_role(source, role, default_domain))
}

/// The node ``:role:`body` `` would be, or `None` when no role answers to
/// that spelling, or `body` is empty.
fn dispatch_as_role(
    role: &str,
    body: &str,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> Option<InlineNode> {
    let kind = matching_role_kind(role, body, ctx)?;
    Some(handle_inline_match(
        kind,
        &spell_role(role, body),
        None,
        default_domain,
        ctx,
    ))
}

/// The node ``:role:`body` `` is read as under `ctx`, with `role` spelled as a
/// document writes it — its domain and an `:external:` prefix included — or
/// `None` when no role answers to that spelling.
///
/// What an editor asks to learn what a role being typed refers to: the
/// parser's own reading, so the role table, the schema's roles and the
/// default domain decide it as they decide every written one.
#[must_use]
pub fn read_role(role: &str, body: &str, ctx: &ParseCtx<'_>) -> Option<InlineNode> {
    dispatch_as_role(role, body, ctx.default_domain, ctx)
}

/// The `kind` tag of the role `name` is in the role table, or `None` when no
/// role answers to it: what makes a name a valid default role.
pub(crate) fn find_role_kind(name: &str, ctx: &ParseCtx<'_>) -> Option<&'static str> {
    matching_role_kind(name, "x", ctx)
}

/// Whether `name` is a role with a fixed name in the document `ctx` parses:
/// one no `.. role::` can take over. Unlike [`is_fixed_role_name`], it is not for
/// the bare name of another domain's role, which means nothing there.
///
/// [`is_fixed_role_name`]: super::regexes::is_fixed_role_name
pub(crate) fn is_fixed_role_in(name: &str, ctx: &ParseCtx<'_>) -> bool {
    let spelled = spell_role(name, "x");
    ROLES.iter().any(|role| {
        role.pattern
            .find(&spelled)
            .is_some_and(|found| found.start() == 0)
            && !is_of_another_domain(role.kind, &spelled, ctx.default_domain)
    })
}

/// ``:role:`body` ``, the spelling the role table reads.
fn spell_role(role: &str, body: &str) -> String {
    format!(":{role}:`{body}`")
}

/// The first role table entry matching `role` written before `body`, as the
/// scan picks among equally-placed matches, or `None` when `body` is empty. A
/// name only the catch-all shape matched counts only if the schema declares it
/// or the document has defined it by now: otherwise it would stay text, which
/// is not a role. The same goes for the bare name of a role the default domain
/// lacks.
fn matching_role_kind(role: &str, body: &str, ctx: &ParseCtx<'_>) -> Option<&'static str> {
    if body.is_empty() {
        return None;
    }
    let spelled = spell_role(role, body);
    let body_start = spelled.len() - body.len() - 1;
    let kind = scan_patterns()
        .find_map(|pattern| pattern.opens(&spelled, body_start).then_some(pattern.kind))?;
    let is_fixed =
        kind != "named_role" && !is_of_another_domain(kind, &spelled, ctx.default_domain);
    let known = is_fixed
        || handle_entity_role_match(&spelled, ctx.schema).is_some()
        || handle_custom_role_match(&spelled, ctx.document_roles()).is_some();
    known.then_some(kind)
}

#[cfg(test)]
mod tests {
    use rinx_ast::{ObjectType, PyObjectType, ScriptPosition};

    use super::*;
    use crate::default_role::DefaultRole;

    fn ctx() -> ParseCtx<'static> {
        ParseCtx::with_domain(Domain::Py)
    }

    #[test]
    fn test_read_role_reads_a_domain_role_in_the_default_domain() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::C);

        // When
        let node = read_role("func", "x", &ctx);

        // Then
        assert!(matches!(
            node,
            Some(InlineNode::DomainObjectReference {
                object_type: ObjectType::C(_),
                ..
            })
        ));
    }

    #[test]
    fn test_read_role_keeps_the_inventory_an_external_prefix_names() {
        // When
        let node = read_role("external+python:py:class", "x", &ctx());

        // Then
        let Some(InlineNode::DomainObjectReference { inventory, .. }) = node else {
            panic!("a domain object reference, got {node:?}");
        };
        assert_eq!(
            inventory,
            rinx_ast::InventorySelector::Named(rinx_ast::InventoryName::new("python").unwrap())
        );
    }

    #[test]
    fn test_read_role_answers_none_for_no_role() {
        // When / Then
        assert_eq!(read_role("nonesuch", "x", &ctx()), None);
    }

    #[test]
    fn test_read_trailer_reads_nothing_before_the_end_string_context() {
        // Given / When / Then
        assert_eq!(read_trailer(""), Some((Trailer::None, 0)));
        assert_eq!(read_trailer(" rest"), Some((Trailer::None, 0)));
        assert_eq!(read_trailer(", rest"), Some((Trailer::None, 0)));
    }

    #[test]
    fn test_read_trailer_reads_a_role() {
        // Given / When / Then
        assert_eq!(
            read_trailer(":sub: rest"),
            Some((Trailer::Role("sub".to_string()), 5))
        );
        assert_eq!(
            read_trailer(":py:func:"),
            Some((Trailer::Role("py:func".to_string()), 9))
        );
    }

    #[test]
    fn test_read_trailer_reads_both_reference_suffixes() {
        // Given / When / Then
        assert_eq!(
            read_trailer("_ rest"),
            Some((Trailer::Reference(ReferenceSuffix::Named), 1))
        );
        assert_eq!(
            read_trailer("__."),
            Some((Trailer::Reference(ReferenceSuffix::Anonymous), 2))
        );
    }

    #[test]
    fn test_read_trailer_reads_a_role_and_a_reference() {
        // Given / When / Then
        assert_eq!(read_trailer(":sub:_"), Some((Trailer::RoleAndReference, 6)));
        assert_eq!(
            read_trailer(":sub:__ x"),
            Some((Trailer::RoleAndReference, 7))
        );
    }

    #[test]
    fn test_read_trailer_falls_back_to_a_shorter_reading() {
        // Given — a role followed by a letter is no role, but the colon may
        // still follow bare text
        // When / Then
        assert_eq!(read_trailer(":sub:y"), Some((Trailer::None, 0)));
    }

    #[test]
    fn test_read_trailer_refuses_what_no_reading_ends() {
        // Given / When / Then
        assert_eq!(read_trailer("x"), None);
        assert_eq!(read_trailer("___"), None);
        assert_eq!(read_trailer("_x"), None);
        assert_eq!(read_trailer("`"), None);
    }

    #[test]
    fn test_leading_underscores_counts_at_most_two() {
        // Given / When / Then
        assert_eq!(leading_underscores("x"), 0);
        assert_eq!(leading_underscores("_x"), 1);
        assert_eq!(leading_underscores("___"), 2);
    }

    #[test]
    fn test_ends_markup_at_the_end_or_before_allowed_characters() {
        // Given / When / Then
        assert!(ends_markup(""));
        assert!(ends_markup(" x"));
        assert!(ends_markup(")"));
        assert!(!ends_markup("x"));
    }

    #[test]
    fn test_find_interpreted_closes_skips_spaced_and_escaped_backquotes() {
        // Given
        let text = crate::inline::escapes::EscapedText::new(r"`a ` \` b`:sub: c`x");

        // When
        let closes = find_interpreted_closes(text.as_str());

        // Then — the spaced and escaped ones close nothing, nor the last,
        // which a letter follows
        assert_eq!(closes, vec![(9, Trailer::Role("sub".to_string()), 5)]);
    }

    #[test]
    fn test_try_match_interpreted_reads_bare_text() {
        // Given
        let text = "a `b c` d";
        let closes = find_interpreted_closes(text);

        // When
        let found = try_match_interpreted(text, 0, 2, &closes);

        // Then
        assert_eq!(
            found,
            Some((
                7,
                InlineMarkup::Interpreted {
                    body: "b c".to_string(),
                    suffix_role: None
                }
            ))
        );
    }

    #[test]
    fn test_try_match_interpreted_reads_a_suffix_role() {
        // Given
        let text = "`2`:sup:";
        let closes = find_interpreted_closes(text);

        // When
        let found = try_match_interpreted(text, 0, 0, &closes);

        // Then
        assert_eq!(
            found,
            Some((
                8,
                InlineMarkup::Interpreted {
                    body: "2".to_string(),
                    suffix_role: Some("sup".to_string())
                }
            ))
        );
    }

    #[test]
    fn test_try_match_interpreted_reads_a_phrase_reference() {
        // Given
        let text = "`link`__ and `x`";
        let closes = find_interpreted_closes(text);

        // When
        let found = try_match_interpreted(text, 0, 0, &closes);

        // Then
        assert_eq!(
            found,
            Some((
                8,
                InlineMarkup::Node(InlineNode::AnonymousReference {
                    text: "link".to_string(),
                    span: None,
                })
            ))
        );
    }

    #[test]
    fn test_first_close_starts_at_the_position() {
        // Given
        let closes = find_interpreted_closes("`a` `b`");

        // When / Then
        assert_eq!(first_close(&closes, 2), Some(&(2, Trailer::None, 0)));
        assert_eq!(first_close(&closes, 3), Some(&(6, Trailer::None, 0)));
        assert_eq!(first_close(&closes, 7), None);
    }

    #[test]
    fn test_opens_role_text_needs_text_right_after_the_backquote() {
        // Given / When / Then
        assert!(opens_role_text(":t:`x`", 4));
        assert!(!opens_role_text(":t:` x`", 4));
        assert!(!opens_role_text(":t:``x``", 4));
        assert!(!opens_role_text(":t:`", 4));
    }

    #[test]
    fn test_read_role_text_ends_at_the_first_backquote_that_closes() {
        // Given / When / Then
        for (text, expected) in [
            (":t:`a ` b` c`", Some((10, None))),
            (
                ":t:`a`:sup: x",
                Some((11, Some(RoleRefusal::MultipleRoles))),
            ),
            (":t:`a`__", Some((8, Some(RoleRefusal::RoleAndReference)))),
            (
                ":t:`a`:sup:_",
                Some((12, Some(RoleRefusal::RoleAndReference))),
            ),
            (":t:`a`s", None),
            (":t:`", None),
        ] {
            let closes = find_interpreted_closes(text);
            assert_eq!(read_role_text(text, 4, &closes), expected, "{text}");
        }
    }

    #[test]
    fn test_ends_interpreted_text_after_an_escaped_space_only() {
        // Given / When / Then
        assert!(ends_interpreted_text("`a"));
        assert!(ends_interpreted_text("`a\0 "));
        assert!(!ends_interpreted_text("`a "));
        assert!(!ends_interpreted_text("`a\0"));
        assert!(!ends_interpreted_text(""));
    }

    #[test]
    fn test_try_match_interpreted_refuses_a_role_and_a_reference() {
        // Given
        let text = "`x`:sub:_";
        let closes = find_interpreted_closes(text);

        // When
        let found = try_match_interpreted(text, 0, 0, &closes);

        // Then
        assert_eq!(
            found,
            Some((
                9,
                InlineMarkup::Node(InlineNode::RefusedRole {
                    text: "`x`:sub:_".to_string(),
                    refusal: RoleRefusal::RoleAndReference,
                    span: None,
                })
            ))
        );
    }

    #[test]
    fn test_try_match_interpreted_leaves_a_backquote_after_a_prefix_role() {
        // Given
        let text = ":a.b:`x`";
        let closes = find_interpreted_closes(text);

        // When / Then
        assert_eq!(try_match_interpreted(text, 0, 5, &closes), None);
    }

    #[test]
    fn test_read_suffix_role_reads_the_longest_name_a_colon_closes() {
        // Given / When / Then
        assert_eq!(read_suffix_role(":sub: x"), Some(("sub", 5)));
        assert_eq!(read_suffix_role(":py:func:"), Some(("py:func", 9)));
        assert_eq!(read_suffix_role(":a:b"), Some(("a", 3)));
        assert_eq!(
            read_suffix_role(":größe:"),
            Some(("größe", 2 + "größe".len()))
        );
    }

    #[test]
    fn test_read_suffix_role_refuses_what_is_no_simple_name() {
        // Given / When / Then
        for after in ["", "sub:", "::", ":a-:", ":e\u{301}:", ":sub"] {
            assert_eq!(read_suffix_role(after), None, "{after:?}");
        }
    }

    #[test]
    fn test_prefix_role_start_finds_the_leftmost_role_ending_the_text() {
        // Given / When / Then
        assert_eq!(prefix_role_start("see :py:func:"), Some(4));
        assert_eq!(prefix_role_start("x:a:b:"), Some(1));
        assert_eq!(prefix_role_start(":größe:"), Some(0));
    }

    #[test]
    fn test_prefix_role_start_refuses_what_is_no_role() {
        // Given / When / Then
        for before in ["", ":", "a:", "::", ":a-:", ":e\u{301}:", ":ab"] {
            assert_eq!(prefix_role_start(before), None, "{before:?}");
        }
    }

    #[test]
    fn test_follows_prefix_role_needs_the_role_where_markup_may_start() {
        // Given / When / Then
        assert!(follows_prefix_role(":ab:`", 0, 4));
        assert!(follows_prefix_role("see :ab:`", 0, 8));
        assert!(!follows_prefix_role("x:ab:`", 0, 5));
        assert!(!follows_prefix_role("see:`", 0, 4));
    }

    #[test]
    fn test_follows_prefix_role_sees_nothing_before_where_the_scan_resumed() {
        // Given / When / Then — glued to a word, unless the scan resumed
        // right before the role; cut off, if it resumed inside it
        assert!(follows_prefix_role("x:ab:`", 1, 5));
        assert!(!follows_prefix_role(":ab:`", 1, 4));
    }

    #[test]
    fn test_is_prefix_role_needs_the_role_to_fill_the_text() {
        // Given / When / Then
        assert!(is_prefix_role("x_:a.b:`", 2, 7));
        assert!(!is_prefix_role("x_ :a.b:`", 2, 8));
        assert!(!is_prefix_role("x_:a.b `", 2, 7));
        assert!(!is_prefix_role("x_`", 2, 2));
        assert!(!is_prefix_role(":a:`x`", 6, 3));
    }

    #[test]
    fn test_refused_shows_the_source() {
        // Given / When
        let node = refused(":ref:`x`_", RoleRefusal::RoleAndReference);

        // Then
        assert_eq!(
            node,
            InlineNode::RefusedRole {
                text: ":ref:`x`_".to_string(),
                refusal: RoleRefusal::RoleAndReference,
                span: None,
            }
        );
    }

    #[test]
    fn test_find_role_kind_knows_a_built_in_role_in_every_spelling() {
        // Given / When / Then
        assert_eq!(find_role_kind("func", &ctx()), Some("func"));
        assert_eq!(find_role_kind("py:func", &ctx()), Some("func"));
        assert_eq!(find_role_kind("t", &ctx()), Some("title-reference"));
        assert_eq!(find_role_kind("any", &ctx()), Some("any"));
    }

    #[test]
    fn test_find_role_kind_refuses_a_name_only_the_catch_all_matched() {
        // Given / When / Then
        assert_eq!(find_role_kind("nonsense", &ctx()), None);
    }

    #[test]
    fn test_find_role_kind_refuses_a_bare_role_of_another_domain() {
        // Given / When / Then
        assert_eq!(find_role_kind("macro", &ctx()), None);
        assert_eq!(find_role_kind("c:macro", &ctx()), Some("macro"));
        assert_eq!(
            find_role_kind("macro", &ParseCtx::with_domain(Domain::C)),
            Some("macro")
        );
    }

    #[test]
    fn test_is_fixed_role_in_asks_the_default_domain_about_a_bare_name() {
        // Given
        let c = ParseCtx::with_domain(Domain::C);

        // When / Then
        for name in ["ref", "Func", "data", "c:macro", "py:class"] {
            assert!(is_fixed_role_in(name, &ctx()), "{name}");
            assert!(is_fixed_role_in(name, &c), "{name}");
        }
        assert!(!is_fixed_role_in("macro", &ctx()));
        assert!(is_fixed_role_in("macro", &c));
        assert!(!is_fixed_role_in("class", &c));
        assert!(!is_fixed_role_in("nope", &c));
    }

    #[test]
    fn test_find_role_kind_refuses_a_name_that_is_not_one() {
        // Given / When / Then
        assert_eq!(find_role_kind("", &ctx()), None);
        assert_eq!(find_role_kind("a b", &ctx()), None);
        assert_eq!(find_role_kind("func:`x` :ref", &ctx()), None);
    }

    #[test]
    fn test_spell_role_writes_the_prefix_form() {
        // Given / When / Then
        assert_eq!(spell_role("sub", "2"), ":sub:`2`");
    }

    #[test]
    fn test_matching_role_kind_prefers_the_first_table_entry() {
        // Given — `:sub:` also has the catch-all's shape
        // When / Then
        assert_eq!(matching_role_kind("sub", "2", &ctx()), Some("script"));
    }

    #[test]
    fn test_matching_role_kind_reads_a_role_around_any_text_but_none() {
        // Given / When / Then
        assert_eq!(matching_role_kind("sub", "a ` b", &ctx()), Some("script"));
        assert_eq!(matching_role_kind("sub", "", &ctx()), None);
    }

    #[test]
    fn test_dispatch_as_role_builds_what_the_prefix_form_builds() {
        // Given / When
        let node = dispatch_as_role("sup", "2", Domain::Py, &ctx());

        // Then
        assert_eq!(
            node,
            Some(InlineNode::Script {
                position: ScriptPosition::Superscript,
                text: "2".to_string(),
                classes: Vec::new(),
            })
        );
    }

    #[test]
    fn test_handle_interpreted_text_reads_a_bare_text_as_a_title_by_default() {
        // Given / When
        let node = handle_interpreted_text("`Dune`", "Dune", None, Domain::Py, &ctx());

        // Then
        assert_eq!(node, InlineNode::TitleReference("Dune".to_string()));
    }

    #[test]
    fn test_handle_interpreted_text_applies_the_configured_default() {
        // Given
        let base = ctx();
        let role = DefaultRole::parse("func", &base).unwrap();
        let ctx = base.with_default_role(&role);

        // When
        let node = handle_interpreted_text("`f`", "f", None, Domain::Py, &ctx);

        // Then
        assert!(matches!(
            node,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(PyObjectType::Function),
                ref name,
                ..
            } if name == "f"
        ));
    }

    #[test]
    fn test_handle_interpreted_text_lets_a_suffix_role_win_over_the_default() {
        // Given / When
        let node = handle_interpreted_text("`2`:sub:", "2", Some("sub"), Domain::Py, &ctx());

        // Then
        assert!(matches!(node, InlineNode::Script { .. }), "{node:?}");
    }

    #[test]
    fn test_handle_interpreted_text_refuses_an_unknown_suffix_role_as_written() {
        // Given / When
        let node = handle_interpreted_text("`x`:nope:", "x", Some("nope"), Domain::Py, &ctx());

        // Then
        assert_eq!(
            node,
            InlineNode::RefusedRole {
                text: "`x`:nope:".to_string(),
                refusal: RoleRefusal::UnknownRole {
                    name: "nope".to_string()
                },
                span: None,
            }
        );
    }
}
