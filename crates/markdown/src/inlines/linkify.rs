//! Addresses without brackets around them: `https://example.org` and
//! `example.org` (markdown-it's `linkify`, a rule for the text and one for what
//! is left of it).
//!
//! An address with the scheme of a web page is read first, so that the `*` and
//! `_` in it are no markup. All others are looked for in the text that the tree
//! has in the end.
//!
//! Neither is a link within a link. While the text of one is read, nobody knows
//! that it is, so [`without_links_in_links`] reads the addresses in it again.
//! markdown-it, which finds the end of the brackets first, reads the text once.
//!
//! # Deviations from markdown-it
//!
//! - An address counts whatever stands behind its text. For `example.org<br>`
//!   markdown-it finds none, unless anything else in the paragraph looks like an
//!   address as well.
//! - A tag `<a>` in the description of an image opens a link behind it too.
//! - Where a `](` could end both an address and the brackets around it, such as
//!   that of `[http://a.b/(](/c)`, the brackets are no link.

use std::ops::Range;

use super::state::{Container, LinkKind, State, Token, TokenKind};
use super::tokenize::read_token;
use crate::definitions::LinkDefinitions;
use crate::html_syntax::{closes_anchor, opens_anchor};
use crate::inline_tree::AutolinkKind;
use crate::linkify::{Form, Found, find, web_address_end};
use crate::options::{Feature, Options};

/// The most characters of a scheme (`MAX_SCHEME_LENGTH`).
const LONGEST_SCHEME: usize = 10;

/// Reads the address whose scheme ends with the `:` at `state.at`, and tells
/// whether there is one.
pub(super) fn read(state: &mut State) -> bool {
    if !state.rest().starts_with("://") || state.open_anchors > 0 {
        return false;
    }
    let before = state.text_before();
    let is_in_scheme = |byte: &u8| byte.is_ascii_alphanumeric() || b"+-.".contains(byte);
    let scheme = before.bytes().rev().take(LONGEST_SCHEME);
    let mut scheme = scheme.take_while(is_in_scheme).count();
    if state.syntax.has(Feature::Escape) && before[..before.len() - scheme].ends_with('\\') {
        // The character behind a backslash is not looked at.
        scheme = scheme.saturating_sub(1);
    }
    let start = state.at - scheme;
    let Some(length) = web_address_end(&state.source[start..]) else {
        return false;
    };
    // They end emphasis around the address.
    let address = state.source[start..start + length].trim_end_matches('*');
    state.take_back(scheme);
    state.push(address.len(), TokenKind::Address(AutolinkKind::Url));
    true
}

/// `tokens`, read from `source`, with those of the text in place of each address
/// in a link.
pub(super) fn without_links_in_links(
    source: &str,
    definitions: &LinkDefinitions,
    options: &Options,
    tokens: Vec<Token>,
) -> Vec<Token> {
    let is_address = |token: &Token| matches!(token.kind, TokenKind::Address(_));
    if !tokens.iter().any(is_address) {
        return tokens;
    }
    let left_out = [
        Feature::Link,
        Feature::Image,
        Feature::FootnoteReference,
        Feature::Linkify,
        Feature::GfmWww,
        Feature::GfmProtocol,
        Feature::GfmEmail,
        Feature::Span,
        Feature::InlineAttributes,
        Feature::ImageAttributes,
    ];
    let options = Options {
        syntax: options.syntax.without_all(left_out.into_iter().collect()),
        ..*options
    };
    let mut kept = Vec::with_capacity(tokens.len());
    // For each link or image that is open, whether it is a link.
    let mut open = Vec::new();
    let mut links = 0;
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token.kind {
            TokenKind::Open(ref container) => {
                let is_link = container.kind() == LinkKind::Link;
                links += usize::from(is_link);
                open.push(is_link);
            }
            TokenKind::Close(_) => links -= usize::from(open.pop() == Some(true)),
            TokenKind::Address(_) if links > 0 => {
                let Range { start, end } = token.range;
                // What starts in the address may end in the text behind it.
                let is_attributes = |token: &Token| matches!(token.kind, TokenKind::Attributes(_));
                let attributes = tokens.next_if(is_attributes);
                let behind = tokens.next_if(|next| next.kind == TokenKind::Text);
                let last = behind.or(attributes);
                let text_end = last.map_or(end, |last| last.range.end);
                let mut state = State::new(&source[start..text_end], definitions, &options);
                while state.at < end - start
                    && let Some(byte) = state.byte(state.at)
                {
                    read_token(&mut state, byte);
                }
                let rest = text_end - start - state.at;
                if rest > 0 {
                    state.push_text(rest);
                }
                kept.extend(state.tokens.into_iter().map(|token| token.moved_by(start)));
                continue;
            }
            _ => {}
        }
        kept.push(token);
    }
    kept
}

/// The parts of the text between the tags `<a>` and `</a>`, and the one before a
/// `</a>` that nothing opens, in order. No address in them is a link.
pub(super) fn within_anchors(source: &str, tokens: &[Token]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // How many links stand around, and how many `</a>` behind without an `<a>`.
    let (mut links, mut open) = (0_usize, 0_usize);
    let mut end = 0;
    for token in tokens.iter().rev() {
        match token.kind {
            // The text of a span is text like that around it.
            TokenKind::Close(LinkKind::Span) | TokenKind::Open(Container::Span) => {}
            TokenKind::Close(_) => links += 1,
            TokenKind::Open(_) => links = links.saturating_sub(1),
            TokenKind::Html if links == 0 => {
                let tag = &source[token.range.clone()];
                if opens_anchor(tag) && open > 0 {
                    open -= 1;
                    if open == 0 {
                        found.push(token.range.end..end);
                    }
                }
                if closes_anchor(tag) {
                    if open == 0 {
                        end = token.range.start;
                    }
                    open += 1;
                }
            }
            _ => {}
        }
    }
    if open > 0 {
        found.push(0..end);
    }
    found.reverse();
    found
}

/// The addresses in `text` that have no scheme or that of no web page.
/// `with_hosts` is whether `example.org` is one, and `follows_character` whether
/// an escaped character or an entity stands right before the text: it is part of
/// an address that starts there.
pub(super) fn addresses(
    text: &str,
    with_hosts: bool,
    follows_character: bool,
) -> impl Iterator<Item = (Range<usize>, AutolinkKind)> {
    let mut at = 0;
    let found = std::iter::from_fn(move || {
        let Found { range, form } = find(text, at, with_hosts)?;
        at = range.end;
        let has_scheme = || {
            let start = text
                .as_bytes()
                .get(range.start..range.start + "mailto:".len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(b"mailto:"))
        };
        let kind = match form {
            Form::Email if !has_scheme() => AutolinkKind::Email,
            Form::Host => AutolinkKind::Host,
            Form::Whole | Form::Email => AutolinkKind::Url,
        };
        Some((range, kind))
    });
    found.filter(move |(range, _)| !(follows_character && range.start == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Syntax;
    use crate::inlines::test_support::read_with;
    use crate::inlines::tokenize::tokenize;

    fn read(source: &str) -> String {
        let syntax = Syntax::MYST.with(Feature::Linkify);
        read_with(source, syntax.with(Feature::FuzzyLinks))
    }

    #[test]
    fn test_read_takes_an_address_before_its_markup() {
        for (source, outline) in [
            ("a http://b.c/*d*_e_ f", "a {auto http://b.c/*d*_e_} f"),
            ("*http://b.c/d*", "{em {auto http://b.c/d}}"),
            ("(ftp://b/`c`)", "({auto ftp://b/`c`})"),
            ("xhttp://b.c ://b", "xhttp://b.c ://b"),
            (r"\http://b.c", r"\http://b.c"),
            (r"\ahttp://b.c", r"\a{auto http://b.c}"),
            (r"\\http://b.c", r"{\\}{auto http://b.c}"),
            ("![http://b.c/*d*](e)", "{image {auto http://b.c/*d}*|e}"),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
    }

    #[test]
    fn test_an_address_in_a_link_is_text_with_its_markup() {
        for (source, outline) in [
            (
                "[http://b.c/*d*&amp;](e) b.de",
                "{link http://b.c/{em d}{&&}|e} {auto http://b.de}",
            ),
            (
                "[b.de a@b.de *//b.de*](e)",
                "{link b.de a@b.de {em //b.de}|e}",
            ),
            ("[http://b.c/[d](e)", "[{auto http://b.c/[d](e)}"),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
        let syntax = Syntax::MYST.with(Feature::Linkify);
        let syntax = syntax.with(Feature::SubstitutionInline);
        assert_eq!(
            read_with("[http://b.c/{{d}} e http://b.c/{{ d }}](f)", syntax),
            "{link http://b.c/{subst d} e http://b.c/{subst d}|f}"
        );
    }

    #[test]
    fn test_addresses_are_found_in_what_is_text() {
        for (source, outline) in [
            (
                "b.de, (a@b.de)",
                "{auto http://b.de}, ({auto mailto:a@b.de})",
            ),
            ("mailto:a@b //b.c", "{auto mailto:a@b} {auto //b.c}"),
            (
                "`b.de` {a}`b.de` <!-- b.de -->",
                "{code b.de} {role a b.de} {html <!-- b.de -->}",
            ),
            ("![b.de](c)", "{image b.de|c}"),
            (r"\*b.de \*(b.de)", r"{\*}b.de {\*}({auto http://b.de})"),
            ("&amp;b.de", "{&&}b.de"),
            (r"\b.de b.de", r"\b.de {auto http://b.de}"),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
        let without = Syntax::MYST.with(Feature::Linkify);
        assert_eq!(
            read_with("b.de a@b.de", without),
            "b.de {auto mailto:a@b.de}"
        );
    }

    #[test]
    fn test_no_address_between_anchors_is_a_link() {
        for (source, is_linked) in [
            ("<a href='c'>b.de</a>", false),
            ("b.de</A >", false),
            ("<a>b.de", true),
            ("</a>b.de", true),
            ("<a>c</a>b.de<a>c</a>", true),
            ("<a><a>c</a>b.de</a>", false),
            ("<a>c</a> [d</a>](e) b.de", true),
            ("b.de<abbr></abbr>", true),
        ] {
            // Given / When / Then
            assert_eq!(
                read(source).contains("{auto http://b.de}"),
                is_linked,
                "{source}"
            );
        }
    }

    #[test]
    fn test_within_anchors_gives_the_parts_in_order() {
        // Given
        let definitions = LinkDefinitions::default();
        let source = "1</a>2<a>3</a>4";
        let mut state = State::new(source, &definitions, &Options::myst(1));
        tokenize(&mut state);

        // When / Then
        assert_eq!(within_anchors(source, &state.tokens), [0..1, 9..10]);
    }
}
