//! What takes the place of a part of the text that no markup was found in:
//! addresses first, and signs in what is left.

use std::ops::Range;

use super::{linkify, replacements};
use crate::inline_tree::AutolinkKind;
use crate::options::{Feature, Syntax};

/// What a piece of text becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece {
    /// The sign put in its place.
    Sign(&'static str),
    /// A link to the address it is.
    Address(AutolinkKind),
}

/// The pieces of `text` that become something else, in order. `syntax` has the
/// rules, and `follows_character` is whether an escaped character or an entity
/// stands right before the text.
pub(super) fn pieces(
    text: &str,
    syntax: Syntax,
    follows_character: bool,
) -> Vec<(Range<usize>, Piece)> {
    let mut found = Vec::new();
    if !syntax.has(Feature::Linkify) && !syntax.has(Feature::Replacements) {
        return found;
    }
    let mut follows_character = follows_character;
    let mut start = 0;
    if syntax.has(Feature::Escape) {
        // A backslash before no punctuation is text, and so is the character
        // behind it. For markdown-it the two are a text of their own, and before
        // a space the backslash alone is.
        while let Some(at) = text[start..].find('\\') {
            let backslash = start + at;
            let Some(escaped) = text[backslash + 1..].chars().next() else {
                break;
            };
            push_pieces(
                text,
                start..backslash,
                syntax,
                follows_character,
                &mut found,
            );
            follows_character = true;
            let length = if escaped == ' ' {
                0
            } else {
                escaped.len_utf8()
            };
            start = backslash + 1 + length;
        }
    }
    push_pieces(
        text,
        start..text.len(),
        syntax,
        follows_character,
        &mut found,
    );
    found
}

/// Adds the pieces in the `part` of `text`, a text of its own.
fn push_pieces(
    text: &str,
    part: Range<usize>,
    syntax: Syntax,
    follows_character: bool,
    found: &mut Vec<(Range<usize>, Piece)>,
) {
    let push_signs = |range: Range<usize>, found: &mut Vec<_>| {
        if syntax.has(Feature::Replacements) {
            let signs = replacements::find(&text[range.clone()]).into_iter();
            found.extend(signs.map(|(sign, by)| (moved(&sign, range.start), Piece::Sign(by))));
        }
    };
    let mut at = part.start;
    if syntax.has(Feature::Linkify) {
        let with_hosts = syntax.has(Feature::FuzzyLinks);
        let addresses = linkify::addresses(&text[part.clone()], with_hosts, follows_character);
        for (address, kind) in addresses {
            let address = moved(&address, part.start);
            push_signs(at..address.start, found);
            at = address.end;
            found.push((address, Piece::Address(kind)));
        }
    }
    push_signs(at..part.end, found);
}

/// `range` counted from `offset` bytes earlier.
const fn moved(range: &Range<usize>, offset: usize) -> Range<usize> {
    range.start + offset..range.end + offset
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with what stands for each piece in braces.
    fn read(text: &str, syntax: Syntax, follows_character: bool) -> String {
        let mut result = String::new();
        let mut at = 0;
        for (range, piece) in pieces(text, syntax, follows_character) {
            result += &text[at..range.start];
            let shown = match piece {
                Piece::Sign(sign) => sign.to_string(),
                Piece::Address(kind) => format!("{{{kind:?} {}}}", &text[range.clone()]),
            };
            result += &shown;
            at = range.end;
        }
        result + &text[at..]
    }

    #[test]
    fn test_pieces_leaves_addresses_alone_when_it_sets_signs() {
        // Given
        let signs = Syntax::MYST.with(Feature::Replacements);
        let both = signs.with(Feature::Linkify);
        let source = "a--b //c.d/e--f (c) g.de";

        // When / Then
        assert_eq!(read(source, Syntax::MYST, false), source);
        assert_eq!(read(source, signs, false), "a–b //c.d/e–f © g.de");
        assert_eq!(read(source, both, false), "a–b {Url //c.d/e--f} © g.de");
        let hosts = both.with(Feature::FuzzyLinks);
        assert_eq!(
            read(source, hosts, false),
            "a–b {Url //c.d/e--f} © {Host g.de}"
        );
    }

    #[test]
    fn test_pieces_starts_again_behind_a_backslash() {
        // Given
        let syntax = [Feature::Linkify, Feature::FuzzyLinks, Feature::Replacements];
        let syntax = syntax.into_iter().fold(Syntax::MYST, Syntax::with);

        // When / Then
        assert_eq!(read(r"?… \b?… ....\", syntax, false), r"?… \b?.. …\");
        assert_eq!(
            read(r"c.de \bc.de c.de", syntax, false),
            r"{Host c.de} \bc.de {Host c.de}"
        );
        assert_eq!(read("c.de c.de", syntax, true), "c.de {Host c.de}");
        assert_eq!(read(r"\ a.de", syntax, false), r"\ {Host a.de}");
        assert_eq!(read(r"a.de/\", syntax, false), r"{Host a.de/\}");
        let without = syntax.without(Feature::Escape);
        assert_eq!(read(r"\a (c.de)", without, false), r"\a ({Host c.de})");
    }

    #[test]
    fn test_push_pieces_counts_from_the_start_of_the_text() {
        // Given
        let mut found = Vec::new();

        // When
        let syntax = Syntax::MYST.with(Feature::Replacements);
        push_pieces("(c)(c)(c)", 3..6, syntax, false, &mut found);

        // Then
        assert_eq!(found, [(3..6, Piece::Sign("©"))]);
        assert_eq!(moved(&(1..2), 3), 4..5);
    }
}
