//! Phrase references: `` `a phrase`_ ``, the anonymous `` `a phrase`__ ``,
//! and either with its destination embedded, `` `text <destination>`_ ``.
//!
//! Where one starts and ends is [`super::interpreted`]'s to find: until the
//! suffix after its closing backquote, it reads as interpreted text does.

use std::sync::LazyLock;

use regex::Regex;
use rinx_ast::{HyperlinkTarget, InlineNode, LinkDestination, TargetName};

use super::escapes::{is_escaped_at, unescape};
use super::link_destination::read_embedded_destination;
use super::markup::one_text;

/// How many underscores follow a phrase reference's closing backquote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReferenceSuffix {
    /// `_`: the phrase names its target, or the target it embeds.
    Named,
    /// `__`: it leads to the next anonymous target, unless it embeds one.
    Anonymous,
}

/// The embedded destination ending a phrase: `text <destination>`, or a
/// phrase that is nothing but one. Blanks or line ends separate it from the
/// text, and only an escaped `<` or `>` may stand in it. The whitespace and
/// escapes docutils refuses just inside the brackets are for
/// [`split_embedded_destination`] to check.
static EMBEDDED_DESTINATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[ \n]+)<(?P<uri>(?:[^<>]|\x00[<>])+)>$").unwrap());

/// The node the reference with `phrase` between its backquotes, still escaped
/// as the scan holds it, and `suffix` after them is.
pub(super) fn phrase_reference(phrase: &str, suffix: ReferenceSuffix) -> InlineNode {
    let embedded = split_embedded_destination(phrase).map(|(text, written)| {
        let destination = read_embedded_destination(written);
        (shown_text(text, written, &destination), destination)
    });
    match (suffix, embedded) {
        (ReferenceSuffix::Named, Some((text, destination))) => InlineNode::Hyperlink {
            text: one_text(text),
            target: HyperlinkTarget::embedded(destination),
            span: None,
        },
        (ReferenceSuffix::Named, None) => InlineNode::Hyperlink {
            text: one_text(phrase.to_string()),
            target: HyperlinkTarget::Reference(TargetName::new(&unescape(phrase))),
            span: None,
        },
        (ReferenceSuffix::Anonymous, Some((text, target))) => InlineNode::AnonymousHyperlink {
            text,
            target,
            span: None,
        },
        (ReferenceSuffix::Anonymous, None) => InlineNode::AnonymousReference {
            text: phrase.to_string(),
            span: None,
        },
    }
}

/// The text of `phrase` and the destination written in the `<…>` it ends
/// with, both still escaped, or `None` when it embeds none.
fn split_embedded_destination(phrase: &str) -> Option<(&str, &str)> {
    let embedded = EMBEDDED_DESTINATION.captures(phrase)?;
    let written = embedded.name("uri")?.as_str();
    let closes = !written.ends_with(char::is_whitespace) && !is_escaped_at(written, written.len());
    (closes && !written.starts_with(char::is_whitespace))
        .then(|| (&phrase[..embedded.get(0).map_or(0, |m| m.start())], written))
}

/// The text a reference embedding `destination`, written as `written`, shows:
/// its own, or, when it has none, the URI, or the name an alias points at —
/// in the case it is written in, where docutils shows it lowercased.
fn shown_text(text: &str, written: &str, destination: &LinkDestination) -> String {
    match destination {
        _ if !text.is_empty() => text.to_string(),
        LinkDestination::Uri(uri) => uri.clone(),
        LinkDestination::Name(_) => unescape(written.strip_suffix('_').unwrap_or(written))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(uri: &str) -> LinkDestination {
        LinkDestination::Uri(uri.to_string())
    }

    #[test]
    fn test_phrase_reference_links_an_embedded_uri() {
        // Given / When / Then
        let phrase = "Rust <https://rust-lang.org>";
        assert_eq!(
            phrase_reference(phrase, ReferenceSuffix::Named),
            InlineNode::Hyperlink {
                text: vec![InlineNode::Text("Rust".to_string())],
                target: HyperlinkTarget::embedded(uri("https://rust-lang.org")),
                span: None,
            }
        );
        assert_eq!(
            phrase_reference(phrase, ReferenceSuffix::Anonymous),
            InlineNode::AnonymousHyperlink {
                text: "Rust".to_string(),
                target: uri("https://rust-lang.org"),
                span: None,
            }
        );
    }

    #[test]
    fn test_phrase_reference_without_a_uri_names_a_target_or_none() {
        // Given / When / Then
        assert_eq!(
            phrase_reference("my target", ReferenceSuffix::Named),
            InlineNode::Hyperlink {
                text: vec![InlineNode::Text("my target".to_string())],
                target: HyperlinkTarget::Reference(TargetName::new("my target")),
                span: None,
            }
        );
        assert_eq!(
            phrase_reference("anon text", ReferenceSuffix::Anonymous),
            InlineNode::AnonymousReference {
                text: "anon text".to_string(),
                span: None,
            }
        );
    }

    #[test]
    fn test_split_embedded_destination_splits_at_the_last_bracket() {
        // Given / When / Then
        for (phrase, expected) in [
            ("a b <u>", Some(("a b", "u"))),
            ("a\n <u\n v>", Some(("a", "u\n v"))),
            ("<u>", Some(("", "u"))),
            ("a <u\0>v>", Some(("a", "u\0>v"))),
            ("a <u> <v>", Some(("a <u>", "v"))),
        ] {
            assert_eq!(split_embedded_destination(phrase), expected, "{phrase:?}");
        }
    }

    #[test]
    fn test_split_embedded_destination_refuses_what_embeds_none() {
        // Given / When / Then
        for phrase in [
            "a", "a<u>", "a <>", "a < u>", "a <u >", "a <u\0>", "a \0<u>", "a <u> b", "a <u<v>",
        ] {
            assert_eq!(split_embedded_destination(phrase), None, "{phrase:?}");
        }
    }

    #[test]
    fn test_shown_text_falls_back_to_the_destination() {
        // Given
        let name = LinkDestination::Name(TargetName::new("Foo"));

        // When / Then
        assert_eq!(shown_text("a", "u", &uri("u")), "a");
        assert_eq!(shown_text("", "a\n b_", &uri("ab_")), "ab_");
        assert_eq!(shown_text("", "Foo\n  _", &name), "Foo");
    }
}
