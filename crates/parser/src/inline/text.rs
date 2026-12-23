//! The inline scan itself: walking a paragraph's text, picking the earliest
//! match among every role and markup candidate, and stripping escape
//! markers off the nodes on the way out.

use regex::Regex;
use rinx_ast::{Domain, InlineNode, Named, RoleRefusal, inline_plain_text};

use super::anchored::{AnchoredPatterns, RoleOpening};
use super::dispatch::handle_inline_match;
use super::escapes::{EscapedText, unescape, unescape_keeping_backslashes};
use super::interpreted::{
    handle_interpreted_text, is_prefix_role, opens_role_text, read_role_text, refused,
};
use super::markup::{Closes, InlineMarkup, find_inline_markup, inline_markup_at};
use super::named_role::find_named_role;
use super::punctuation::may_open_markup_at;
use super::regexes::{Reads, scan_patterns};
use super::scan_ahead::Ahead;
use super::simple_reference::{find_simple_reference, simple_reference_at};
use super::source_map::SourceMap;
use super::syntax::{internal_target_name, record_inline_syntax};
use super::typography::typeset_nodes;
use crate::context::ParseCtx;

/// Parses a plain text string into a list of [`InlineNode`]s, recording where
/// each cross-reference role was written.
///
/// `default_domain` resolves any bare (unprefixed) domain role, e.g. `:func:`,
/// to a concrete [`Domain`] — mirroring how bare directives are resolved.
///
/// The positions come from `map`, which the caller built while it reflowed the
/// source into `raw_text`; `ctx` is what turns the map's own line/column
/// offsets into absolute ones. Spans land on the nodes here rather than inside
/// each role parser because this is the only place a match's extent is known:
/// `start`/`end` below are exactly it, and the escape rewrite is deliberately
/// length-preserving so they still address the original text.
pub(crate) fn parse_inline_text_mapped(
    raw_text: &str,
    default_domain: Domain,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    shown_nodes(scan_inline_text(raw_text, default_domain, map, ctx), ctx)
}

/// [`parse_inline_text_mapped`], also returning the text the nodes hold as it
/// was written, for a text that names something.
///
/// It lacks smart typography, which docutils applies long after Sphinx took
/// the name: `a -- b` shows a dash and is still named `a -- b`.
pub(crate) fn parse_named_inline_text(
    raw_text: &str,
    default_domain: Domain,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) -> (Vec<InlineNode>, String) {
    let scanned = scan_inline_text(raw_text, default_domain, map, ctx);
    let written: Vec<InlineNode> = scanned.iter().cloned().map(unescape_node).collect();
    (shown_nodes(scanned, ctx), inline_plain_text(&written))
}

/// [`parse_inline_text_mapped`] for the text of a title, also returning what
/// the title is called where its nodes do not say it (see
/// [`rinx_ast::written_name`]): where a substitution or smart typography
/// changes what it shows.
pub(crate) fn parse_titling_inline_text(
    raw_text: &str,
    default_domain: Domain,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) -> (Vec<InlineNode>, Option<String>) {
    let (nodes, name) = parse_named_inline_text(raw_text, default_domain, map, ctx);
    let differs = has_substitution(&nodes) || inline_plain_text(&nodes) != name;
    (nodes, differs.then_some(name))
}

/// Whether what `nodes` show depends on a substitution's definition.
pub(crate) fn has_substitution(nodes: &[InlineNode]) -> bool {
    nodes
        .iter()
        .any(|node| matches!(node, InlineNode::SubstitutionReference { .. }))
}

/// The scanned nodes as the document holds them: their prose set in smart
/// typography, unless the library's configuration turns it off, and their
/// escape markers gone.
fn shown_nodes(mut scanned: Vec<InlineNode>, ctx: &ParseCtx<'_>) -> Vec<InlineNode> {
    if ctx.smartquotes() {
        typeset_nodes(&mut scanned);
    }
    scanned.into_iter().map(unescape_node).collect()
}

/// The nodes of [`parse_inline_text_mapped`], their text still holding escape
/// markers and no smart typography.
fn scan_inline_text(
    raw_text: &str,
    default_domain: Domain,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    // Rewrite escapes to markers once, up front, and match markup over that
    // form for the rest of the function. The rewrite preserves byte lengths,
    // so every offset below means the same thing it did before.
    let escaped = EscapedText::new(raw_text);
    let paragraph_text = escaped.as_str();

    let mut finders = Finders::new(paragraph_text, AnchoredPatterns::shared());
    let mut inlines = Vec::new();
    // Where the plain text not yet pushed starts, and where the scan resumes:
    // apart while start-strings that stay text are passed over, so the text
    // around them still reaches smart typography as one run.
    let mut text_start = 0;
    let mut from = 0;

    while from < paragraph_text.len() {
        let earliest = finders.earliest(paragraph_text, from);
        let Some((start, end, candidate)) = earliest else {
            break;
        };
        let mut node = match candidate {
            Candidate::Markup(InlineMarkup::Text) => {
                from = end;
                continue;
            }
            Candidate::Role(RoleMatch {
                refusal: Some(refusal),
                ..
            }) => refused(&paragraph_text[start..end], refusal),
            Candidate::Role(RoleMatch {
                kind,
                refusal: None,
            }) => handle_inline_match(kind, &paragraph_text[start..end], None, default_domain, ctx),
            Candidate::Markup(InlineMarkup::Node(node)) => node,
            Candidate::Markup(InlineMarkup::Interpreted { body, suffix_role }) => {
                handle_interpreted_text(
                    &paragraph_text[start..end],
                    &body,
                    suffix_role.as_deref(),
                    default_domain,
                    ctx,
                )
            }
        };
        if start > text_start {
            inlines.push(InlineNode::Text(
                paragraph_text[text_start..start].to_string(),
            ));
        }
        if let InlineNode::InternalTarget { name, .. } = &mut node {
            let written = internal_target_name(&paragraph_text[start..end]);
            let span = map.span(start + written.start, start + written.end, ctx);
            *name = Named::new(name.value().clone(), ctx.record_name(span));
        }
        record_inline_syntax(&paragraph_text[start..end], &node, start, map, ctx);
        let span = map.span(start, end, ctx);
        inlines.push(node.with_span(span));
        text_start = end;
        from = end;
    }
    if text_start < paragraph_text.len() {
        inlines.push(InlineNode::Text(paragraph_text[text_start..].to_string()));
    }
    inlines
}

/// Every finder the scan asks, with what each found ahead of it (see
/// [`super::scan_ahead`]) and the paragraph's end-strings.
struct Finders<'p> {
    closes: Closes,
    anchored: &'p AnchoredPatterns,
    roles: Vec<Ahead<RoleMatch>>,
    markup: Ahead<InlineMarkup>,
    references: Ahead<InlineNode>,
}

impl<'p> Finders<'p> {
    fn new(text: &str, anchored: &'p AnchoredPatterns) -> Self {
        Self {
            closes: Closes::find(text),
            anchored,
            roles: scan_patterns().map(|_| Ahead::new()).collect(),
            markup: Ahead::new(),
            references: Ahead::new(),
        }
    }

    /// The earliest construct in `text` at or after `from`, where the scan
    /// resumed, as its start and end byte offsets: the longest among those
    /// starting there, and the first finder's among equally long ones.
    ///
    /// As docutils goes on with the rest of the string, every finder sees
    /// nothing before `from`: the position after whatever the scan consumed —
    /// a construct, or a start-string it refused — counts as a text start.
    fn earliest(&mut self, text: &str, from: usize) -> Option<(usize, usize, Candidate)> {
        let rest = &text[from..];
        let opening = RoleOpening::read(rest);
        let closes = self.closes.interpreted();
        let mut all_matches = Vec::new();
        for (index, (pattern, ahead)) in scan_patterns().zip(&mut self.roles).enumerate() {
            let kind = pattern.kind;
            let found = ahead.find(
                from,
                || {
                    let opened = from + self.anchored.find(index, &pattern, opening, rest)?;
                    if !opens_role_text(text, opened) {
                        return None;
                    }
                    let (end, refusal) = read_role_text(text, opened, closes)?;
                    Some((from, end, RoleMatch { kind, refusal }))
                },
                || {
                    let (start, opened) = match pattern.reads {
                        Reads::RolesNamed { names, regex } => writes_role(names, &text[from..])
                            .then(|| find_role_opening(regex, text, from))
                            .flatten(),
                        Reads::AnyRole => find_named_role(text, from),
                    }?;
                    let (end, refusal) = read_role_text(text, opened, closes)?;
                    Some((start, end, RoleMatch { kind, refusal }))
                },
            );
            if let Some((start, end, role)) = found {
                all_matches.push((start, end, Candidate::Role(role)));
            }
        }
        // A backquote read as opening bare text is a role's, once the scan
        // resumed right at the role: `x_:a.b:` before it.
        self.markup
            .forget_if(|start| is_prefix_role(text, from, start));
        let found = self.markup.find(
            from,
            || inline_markup_at(text, from, from, &self.closes),
            || find_inline_markup(text, from, &self.closes),
        );
        if let Some((start, end, markup)) = found {
            all_matches.push((start, end, Candidate::Markup(markup)));
        }
        let found = self.references.find(
            from,
            || simple_reference_at(text, from),
            || find_simple_reference(text, from),
        );
        if let Some((start, end, node)) = found {
            all_matches.push((start, end, Candidate::Markup(InlineMarkup::Node(node))));
        }
        all_matches
            .into_iter()
            .min_by_key(|(start, end, _)| (*start, std::cmp::Reverse(*end)))
    }
}

/// Whether `text` holds the end of a role of one of `names`, ``name:` ``, in
/// any letter case.
///
/// Asked before a role's pattern is searched for: a pattern is compiled when
/// first used, and compiling those of roles a document never writes costs a
/// `rinx parse` process more than parsing a short document does.
fn writes_role(names: &[&str], text: &str) -> bool {
    text.match_indices(":`").any(|(end, _)| {
        let before = &text.as_bytes()[..end];
        names.iter().any(|name| {
            before
                .len()
                .checked_sub(name.len())
                .is_some_and(|start| before[start..].eq_ignore_ascii_case(name.as_bytes()))
        })
    })
}

/// The earliest role `pattern` finds in `text` at or after byte `from`, where
/// the scan resumed, as where it starts and where its text does: one starting
/// where docutils' start-string context allows markup to open — `from` itself
/// always does — whose backquote [`opens_role_text`].
///
/// The role patterns are matched against the text itself, so they cannot see
/// what surrounds them; asked here, ``word:func:`x` `` and ``:func:` x` ``
/// stay text, as `mid*word*` and `* x*` do.
fn find_role_opening(pattern: &Regex, text: &str, from: usize) -> Option<(usize, usize)> {
    let mut search_from = from;
    loop {
        let found = pattern.find_at(text, search_from)?;
        if may_open_markup_at(&text[from..], found.start() - from)
            && opens_role_text(text, found.end())
        {
            return Some((found.start(), found.end()));
        }
        search_from = found.start() + text[found.start()..].chars().next()?.len_utf8();
    }
}

/// One construct the scan could read next: a role from the role table, or
/// what the markup scan found.
#[derive(Debug, PartialEq, Eq)]
enum Candidate {
    Role(RoleMatch),
    Markup(InlineMarkup),
}

/// A role written before its text: its `kind` tag, and why it is refused when
/// what follows its text is something a role cannot also have — see
/// [`read_role_text`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct RoleMatch {
    kind: &'static str,
    refusal: Option<RoleRefusal>,
}

/// Strips escape markers from every text field of a node on its way out of
/// [`parse_inline_text_mapped`].
///
/// Every node is funnelled through here rather than unescaped at each of the
/// two dozen places one gets built, because that turns the "no marker ever
/// reaches the AST" guarantee into something the compiler checks: the match is
/// exhaustive, so a variant added later cannot quietly start leaking markers
/// into the rendered HTML.
///
/// Smart typography has already run by this point, and deliberately so — it
/// sees the escaped form, which is why `\-\-` stays two hyphens instead of
/// becoming an en dash, matching docutils' smartquotes transform.
///
/// [`InlineNode::Literal`], [`InlineNode::Math`] and the source an
/// [`InlineNode::RefusedRole`] shows are the verbatim contexts, so their
/// markers turn back into backslashes; every other field —
/// [`InlineNode::Code`]'s included — takes the display form, in which an
/// escaped space disappears entirely.
fn unescape_node(mut node: InlineNode) -> InlineNode {
    match &mut node {
        InlineNode::Literal(content) => *content = unescape_keeping_backslashes(content),
        // A refusal shows the source as it is written. Its own fields were
        // unescaped before it was refused.
        InlineNode::RefusedRole { text, .. } => *text = unescape_keeping_backslashes(text),
        InlineNode::Text(text)
        | InlineNode::Emphasis(text)
        | InlineNode::Strong(text)
        | InlineNode::Program(text)
        | InlineNode::Script { text, .. }
        | InlineNode::TitleReference(text)
        // The name was unescaped while it was read, before typography.
        | InlineNode::InternalTarget { text, .. }
        // Unlike an inline literal, `:code:` is interpreted text: Sphinx's
        // `code_role` is handed it escaped, so `\*` shows `*` and `\\` a
        // single backslash.
        | InlineNode::Code { text, .. }
        | InlineNode::AnonymousReference { text, .. }
        // A hyperlink's target was unescaped while it was read, since only
        // the escaped form shows whether a trailing underscore makes it an
        // alias (see `link_destination`), so only the text is left.
        | InlineNode::Hyperlink { text, .. }
        | InlineNode::AnonymousHyperlink { text, .. }
        // A `:numref:` title was unescaped before it was parsed into a format
        // (see `roles::numref`), so only the label is left.
        | InlineNode::NumberReference { target: text, .. } => *text = unescape(text),
        // The target was unescaped before it was parsed (see
        // `roles::registry`), so only the title is left.
        InlineNode::RegistryReference { display, .. } => {
            *display = display.as_deref().map(unescape);
        }
        InlineNode::Reference {
            display, target, ..
        }
        | InlineNode::AnyReference {
            display, target, ..
        }
        | InlineNode::DocReference {
            display, target, ..
        } => {
            *display = display.as_deref().map(unescape);
            *target = unescape(target);
        }
        // The file is re-split after unescaping, so an escaped character can
        // never decide whether it names a URL or a project file.
        InlineNode::DownloadReference {
            display, target, ..
        } => {
            *display = display.as_deref().map(unescape);
            *target = rinx_ast::AssetUri::new(&unescape(target.as_written()));
        }
        InlineNode::EntityReference {
            display, target, ..
        }
        | InlineNode::TermReference {
            display,
            term: target,
            ..
        }
        | InlineNode::OptionReference {
            display, target, ..
        }
        | InlineNode::DomainObjectReference {
            display,
            name: target,
            ..
        } => {
            *display = unescape(display);
            *target = unescape(target);
        }
        // LaTeX is a verbatim context, like `InlineNode::Literal`: its
        // backslashes are content (`\alpha`, `\\`), so the markers turn back
        // into backslashes rather than being dropped.
        InlineNode::Math { latex, .. } => *latex = unescape_keeping_backslashes(latex),
        // An equation label and a substitution name are identifiers, not
        // LaTeX or prose, so they take the display form like every other
        // cross-reference target.
        InlineNode::EquationReference { label: name, .. }
        | InlineNode::SubstitutionReference { name, .. } => *name = unescape(name),
        // A `:pep-reference:`'s or `:rfc-reference:`'s number was unescaped
        // before it was parsed (see `roles::pep_reference`), and it is all
        // the node holds; an `:index:`'s title and target were both unescaped
        // before the target was parsed into entries (see `roles::index`). An
        // inline image is never produced by the inline
        // scan itself — only by the whole-document substitution resolver
        // splicing an already-built node in after this function has already
        // run on it once.
        InlineNode::DocutilsPepReference { .. }
        | InlineNode::DocutilsRfcReference { .. }
        | InlineNode::IndexReference { .. }
        | InlineNode::InlineImage(_) => {}
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nodes and name of the title `raw`.
    fn titled(raw: &str) -> (Vec<InlineNode>, Option<String>) {
        parse_titling_inline_text(raw, Domain::Py, &SourceMap::none(), &ParseCtx::default())
    }

    #[test]
    fn test_parse_titling_inline_text_names_a_title_showing_something_else() {
        // Given / When / Then
        for (raw, name) in [
            ("*Plain* title", None),
            ("What's *new*", Some("What's new")),
            ("|new| title", Some("new title")),
        ] {
            assert_eq!(titled(raw).1.as_deref(), name, "{raw}");
        }
    }

    #[test]
    fn test_shown_nodes_leaves_the_text_as_written_when_configured() {
        // Given
        let config = crate::ParserConfig {
            smartquotes: false,
            ..crate::ParserConfig::default()
        };
        let plain = ParseCtx::default();
        let off = plain.with_parser_config(&config);
        let written = || vec![InlineNode::Text("it's 1--2\u{0}*".to_string())];

        // When / Then
        assert_eq!(
            shown_nodes(written(), &off),
            [InlineNode::Text("it's 1--2*".to_string())]
        );
        assert_eq!(
            shown_nodes(written(), &ParseCtx::default()),
            [InlineNode::Text("it\u{2019}s 1\u{2013}2*".to_string())]
        );
    }

    #[test]
    fn test_has_substitution_finds_a_reference_among_other_nodes() {
        // Given / When / Then
        for (raw, expected) in [("a *b* |c|", true), ("a *b* ``|c|``", false), ("", false)] {
            let ctx = ParseCtx::default();
            let nodes = parse_inline_text_mapped(raw, Domain::Py, &SourceMap::none(), &ctx);
            assert_eq!(has_substitution(&nodes), expected, "{raw}");
        }
    }

    #[test]
    fn test_parse_named_inline_text_names_what_was_written() {
        // Given
        let raw = r"*a* -- **b--c** ``d\`` \*e |f| :ref:`g <h>`";

        // When
        let (nodes, name) =
            parse_named_inline_text(raw, Domain::Py, &SourceMap::none(), &ParseCtx::default());

        // Then — markup and escapes gone, typography only in what is shown
        assert_eq!(name, r"a -- b--c d\ *e f g");
        assert_eq!(
            inline_plain_text(&nodes),
            "a \u{2013} b\u{2013}c d\\ *e f g"
        );
    }

    #[test]
    fn test_writes_role_looks_for_a_name_before_a_backquote() {
        // Given
        let names = ["pep", "rfc"];

        // When / Then
        assert!(writes_role(&names, "See :pep:`8`."));
        assert!(writes_role(&names, "é :RFC:`1`"));
        assert!(!writes_role(&names, "See :ref:`a` and pep:8"));
        assert!(!writes_role(&names, "p:`x`"));
        assert!(!writes_role(&names, ""));
    }

    #[test]
    fn test_find_role_opening_skips_a_role_glued_to_a_word() {
        // Given — a non-ASCII letter, so the retry steps a whole character
        let pattern = Regex::new(":r:`").unwrap();

        // When / Then
        assert_eq!(
            find_role_opening(&pattern, "a:r:`x` b :r:`y`", 0),
            Some((10, 14))
        );
        assert_eq!(
            find_role_opening(&pattern, "\u{e9}:r:`x` and b:r:`y`", 0),
            None
        );
    }

    #[test]
    fn test_find_role_opening_skips_a_backquote_that_opens_no_text() {
        // Given
        let pattern = Regex::new(":r:`").unwrap();
        let text = ":r:` x` :r:``y`` :r:`z`";

        // When / Then
        assert_eq!(find_role_opening(&pattern, text, 0), Some((17, 21)));
    }

    #[test]
    fn test_find_role_opening_reads_from_as_a_text_start() {
        // Given — the scan resumed right after a word
        let pattern = Regex::new(":r:`").unwrap();

        // When / Then
        assert_eq!(
            find_role_opening(&pattern, "word:r:`x` (:r:`y`)", 4),
            Some((4, 8))
        );
    }

    #[test]
    fn test_finders_earliest_refuses_a_role_with_a_second_one_after_it() {
        // Given — read by searching on, and right where the scan resumed
        for text in ["a :title:`b`:sup:", "*:title:`b`:sup:"] {
            let from = 1;
            let mut finders = Finders::new(text, AnchoredPatterns::shared());
            finders.earliest(text, 0);

            // When
            let found = finders.earliest(text, from);

            // Then
            assert!(
                matches!(
                    &found,
                    Some((
                        _,
                        end,
                        Candidate::Role(RoleMatch {
                            refusal: Some(RoleRefusal::MultipleRoles),
                            ..
                        })
                    )) if *end == text.len()
                ),
                "{text}: {found:?}"
            );
        }
    }

    #[test]
    fn test_finders_earliest_prefers_the_earliest_then_the_longest() {
        // Given — a role, and an emphasis before it
        let text = "*a* :title:`b`";
        let mut finders = Finders::new(text, AnchoredPatterns::shared());

        // When / Then
        assert_eq!(
            finders.earliest(text, 0),
            Some((
                0,
                3,
                Candidate::Markup(InlineMarkup::Node(InlineNode::Emphasis("a".to_string())))
            ))
        );
        assert!(matches!(
            finders.earliest(text, 3),
            Some((4, 14, Candidate::Role(_)))
        ));
    }

    #[test]
    fn test_finders_earliest_reads_a_role_right_where_the_scan_resumed() {
        // Given — glued to an asterisk that opens nothing
        let text = "*:title:`b`";
        let mut finders = Finders::new(text, AnchoredPatterns::shared());

        // When
        let first = finders.earliest(text, 0);
        let second = finders.earliest(text, 1);

        // Then
        assert!(
            matches!(
                first,
                Some((0, 1, Candidate::Markup(InlineMarkup::Node(_))))
            ),
            "{first:?}"
        );
        assert!(
            matches!(second, Some((1, 11, Candidate::Role(_)))),
            "{second:?}"
        );
    }

    #[test]
    fn test_finders_earliest_compiles_an_anchored_copy_only_for_a_role_it_reads() {
        // Given — plain text, a construct a colon or a backquote follows, and
        // a role right after one: a process parses one document, so every
        // copy compiled is startup time each document of a build pays
        for (text, compiled) in [
            ("Hello.", vec![]),
            ("*a* and :sup:`2` or ``b``: `c`.", vec![]),
            ("``a``:sup:`2`", vec!["script"]),
        ] {
            let anchored = AnchoredPatterns::new();
            let mut finders = Finders::new(text, &anchored);

            // When
            let mut from = 0;
            while let Some((_, end, _)) = finders.earliest(text, from) {
                from = end;
            }

            // Then
            assert_eq!(anchored.compiled_kinds(), compiled, "{text}");
        }
    }
}
