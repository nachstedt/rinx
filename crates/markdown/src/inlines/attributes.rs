//! `{.class}` behind the markup it is about (mdit-py-plugins' `attrs/index.py`,
//! the rule `attr`).
//!
//! In one thing it deviates: markdown-it looks for the end of a link's text
//! without reading attributes, so a `]` in one ends the text there. Here
//! `` [`a`{b="]"}](/u) `` is a link.

use super::state::{LinkKind, State, Token, TokenKind};
use crate::attributes::scan;
use crate::options::{Feature, Syntax};

/// What reads attributes behind other markup.
pub(super) const ATTRIBUTES: Syntax = Syntax::NONE
    .with(Feature::InlineAttributes)
    .with(Feature::ImageAttributes);

/// Reads the attributes whose `{` is at `state.at`, and tells whether there are
/// any. They stand directly behind what they are about, or behind others.
pub(super) fn read(state: &mut State) -> bool {
    let mut tokens = state.tokens.iter().rev();
    let last = tokens.next();
    let about = match last.map(|token| &token.kind) {
        Some(TokenKind::Attributes(_)) => tokens.next(),
        _ => last,
    };
    let may_have = about.is_some_and(|token| may_have_attributes(&token.kind, state.syntax));
    may_have && push(state)
}

/// Whether attributes may follow a token of this `kind`.
const fn may_have_attributes(kind: &TokenKind, syntax: Syntax) -> bool {
    match kind {
        TokenKind::Close(LinkKind::Image) => syntax.has_any(ATTRIBUTES),
        TokenKind::Code(_)
        | TokenKind::Close(_)
        | TokenKind::Autolink(_)
        | TokenKind::Address(_) => syntax.has(Feature::InlineAttributes),
        _ => false,
    }
}

/// Adds the attributes at `state.at` to the last token, or as one of their own.
/// Tells whether there are any.
pub(super) fn push(state: &mut State) -> bool {
    let Some((found, end)) = scan(state.source, state.at) else {
        return false;
    };
    if let Some(Token {
        range,
        kind: TokenKind::Attributes(before),
    }) = state.tokens.last_mut()
    {
        before.extend(found);
        range.end = end;
        state.at = end;
    } else {
        state.push(end - state.at, TokenKind::Attributes(found));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::read_with;

    /// What `source` holds with all that reads attributes.
    fn read(source: &str) -> String {
        let syntax = Syntax::MYST.with(Feature::Span);
        read_with(source, syntax.with(Feature::InlineAttributes))
    }

    #[test]
    fn test_read_takes_those_behind_code_links_images_and_spans() {
        // Given
        let cases = [
            ("`a`{.b}c", "{code a}<.b>c"),
            ("[x](/u){#i .b c=\"d e\"}", "{link x|/u}<#i .b c=d e>"),
            ("[a]{.b}", "{link a|/a Shortcut}<.b>"),
            ("![a]{.b}", "{image a|/a Shortcut}<.b>"),
            ("<hh:i>{.b}", "{auto hh:i}<.b>"),
            ("[x]{.b}{.c}{#d}", "{span x}<.b .c #d>"),
            ("`a`{}{.b}", "{code a}<.b>"),
            ("`a`{.b\n.c}", "{code a}<.b .c>"),
            ("*`a`{.b}*", "{em {code a}<.b>}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read(source), expected, "{source}");
        }
    }

    #[test]
    fn test_read_leaves_what_stands_behind_anything_else() {
        // Given
        let cases = [
            ("a{.b}", "a{.b}"),
            ("`a` {.b}", "{code a} {.b}"),
            ("*a*{.b}", "{em a}{.b}"),
            ("{r}`a`{.b}", "{role r a}{.b}"),
            ("[^a]{.b}", "{footnote a}{.b}"),
            ("<i>{.b}", "{html <i>}{.b}"),
            ("`a`{b}`c`", "{code a}{role b c}"),
            ("`a`{b", "{code a}{b"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read(source), expected, "{source}");
        }
    }

    #[test]
    fn test_read_takes_those_of_images_alone() {
        // Given
        let syntax = Syntax::MYST.with(Feature::ImageAttributes);
        let source = "![a]{.b}{.c} [a]{.b} `a`{.b} [x]{.b}";

        // When / Then
        assert_eq!(
            read_with(source, syntax),
            "{image a|/a Shortcut}<.b .c> {link a|/a Shortcut}{.b} {code a}{.b} [x]{.b}"
        );
    }

    #[test]
    fn test_may_have_attributes_depends_on_the_syntax() {
        // Given
        let images = Syntax::NONE.with(Feature::ImageAttributes);

        // When / Then
        assert!(may_have_attributes(
            &TokenKind::Close(LinkKind::Image),
            images
        ));
        assert!(!may_have_attributes(
            &TokenKind::Close(LinkKind::Span),
            images
        ));
        assert!(!may_have_attributes(&TokenKind::Text, ATTRIBUTES));
    }
}
