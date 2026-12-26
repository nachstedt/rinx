//! Curly quotes for straight ones (markdown-it's core rule `smartquotes`).
//!
//! It goes over the finished tree, since a quote may close behind any markup:
//! `"a *b*"`. The tree is taken apart into [`Piece`]s, [`curl`] decides for each
//! quote in them, and the tree takes the decisions in the same order.
//!
//! An address in the text stays as it is written. markdown-it-py sets the quotes
//! in it, and shows one that does not exist.

use std::vec;

use crate::characters::{is_punctuation, is_whitespace};
use crate::inline_tree::{Inline, InlineKind, Link, SpanOfText};
use crate::text::{TextPositions, ZeroBasedPosition, ZeroBasedSpan};

/// With this many quotes open, all of them stay straight (`MAX_OPENERS`).
const MAX_OPENERS: usize = 1000;

const APOSTROPHE: &str = "\u{2019}";

/// The quotes that take the place of a pair.
const fn curly(is_single: bool) -> [&'static str; 2] {
    if is_single {
        ["\u{2018}", "\u{2019}"]
    } else {
        ["\u{201c}", "\u{201d}"]
    }
}

/// Sets the quotes in `nodes`, all that was read from `source`, of which
/// `positions` knows the places.
pub(super) fn typeset(nodes: &mut Vec<Inline>, source: &str, positions: &TextPositions) {
    let source = Source { source, positions };
    let mut pieces = Vec::new();
    source.push_pieces(nodes, 0, &mut pieces);
    let quotes = curl(&pieces);
    if quotes.iter().any(Option::is_some) {
        replace(nodes, &mut quotes.into_iter());
    }
}

/// What a quote is judged by.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'n> {
    /// Text, which may hold quotes, in this many containers.
    Text { level: usize, text: &'n str },
    /// Whatever else is shown, whose first and last characters count for the
    /// quotes beside it.
    Shown { first: char, last: char },
    /// The end of a line, which counts as a space.
    LineEnd,
    /// The end of a container that stands in this many others. What was opened
    /// in it does not close behind it.
    End(usize),
}

/// The text the tree was read from.
struct Source<'s, 'a> {
    source: &'s str,
    positions: &'s TextPositions<'a>,
}

impl Source<'_, '_> {
    /// Adds what is in `nodes`, which are in `level` containers, to `pieces`.
    fn push_pieces<'n>(&self, nodes: &'n [Inline], level: usize, pieces: &mut Vec<Piece<'n>>) {
        for node in nodes {
            let shown = match &node.kind {
                InlineKind::Text(text) => {
                    pieces.push(Piece::Text { level, text });
                    continue;
                }
                InlineKind::SoftBreak | InlineKind::HardBreak => {
                    pieces.push(Piece::LineEnd);
                    continue;
                }
                InlineKind::Emphasis(content)
                | InlineKind::Strong(content)
                | InlineKind::Strikethrough(content)
                | InlineKind::Span(SpanOfText { content, .. }) => {
                    self.push_pieces(content, level + 1, pieces);
                    pieces.push(Piece::End(level));
                    continue;
                }
                InlineKind::Link(link) => {
                    self.push_pieces(&link.content, level + 1, pieces);
                    pieces.push(Piece::End(level));
                    continue;
                }
                InlineKind::Escaped(character) => shown(character.encode_utf8(&mut [0; 4])),
                InlineKind::Entity(text) | InlineKind::Html(text) => shown(text),
                InlineKind::Typeset(text) => shown(text),
                InlineKind::Code(code) => shown(&code.content),
                InlineKind::Math(math) => shown(&math.content),
                InlineKind::Substitution(content) => shown(content),
                InlineKind::Role(role) => shown(&role.content),
                InlineKind::Autolink(autolink) => shown(&autolink.address),
                InlineKind::Image(link) => shown(self.description(link)),
                // As in the original, it counts as nothing.
                InlineKind::FootnoteReference(_) => None,
            };
            pieces.extend(shown);
        }
    }

    /// The description of the image `link` as written, by which it is judged.
    fn description(&self, link: &Link) -> &str {
        let ZeroBasedSpan { start, end } = link.content_span;
        let range = self.positions.offset_of(start)..self.positions.offset_of(end);
        self.source.get(range).unwrap_or_default()
    }
}

/// The piece that shows `text`, unless it is empty.
fn shown(text: &str) -> Option<Piece<'static>> {
    let first = text.chars().next()?;
    let last = text.chars().next_back()?;
    Some(Piece::Shown { first, last })
}

/// A quote that may start something and has not been closed.
struct Opener {
    /// Its number among all quotes.
    index: usize,
    is_single: bool,
    level: usize,
    /// How many openers stand below the nearest one of the other kind,
    /// including that one: 0 if there is none.
    up_to_other: usize,
}

/// What takes the place of each quote in `pieces`, in order. `None` for one that
/// stays (`process_inlines`).
fn curl(pieces: &[Piece]) -> Vec<Option<&'static str>> {
    let mut found = Vec::new();
    let mut openers: Vec<Opener> = Vec::new();
    let mut before = ' ';
    for (at, piece) in pieces.iter().enumerate() {
        let (level, text) = match *piece {
            Piece::Text { level, text } => (level, text),
            Piece::Shown { last, .. } => {
                before = last;
                continue;
            }
            Piece::LineEnd => {
                before = ' ';
                continue;
            }
            Piece::End(level) => {
                let kept = openers.partition_point(|opener| opener.level <= level);
                openers.truncate(kept);
                continue;
            }
        };
        for (start, quote) in text.char_indices() {
            let last = std::mem::replace(&mut before, quote);
            if !is_quote(quote) {
                continue;
            }
            let is_single = quote == '\'';
            let next = text[start + 1..].chars().next();
            let next = next.unwrap_or_else(|| first_character(&pieces[at + 1..]));
            let (can_open, can_close) = roles(last, quote, next);
            let index = found.len();
            found.push(None);
            if !can_open && !can_close {
                // Within a word.
                found[index] = is_single.then_some(APOSTROPHE);
                continue;
            }
            if can_close && let Some(opener) = opener_of(&openers, is_single, level) {
                let [open, close] = curly(is_single);
                found[index] = Some(close);
                found[openers[opener].index] = Some(open);
                openers.truncate(opener);
            } else if can_open {
                if openers.len() >= MAX_OPENERS {
                    return Vec::new();
                }
                let up_to_other = match openers.last() {
                    Some(last) if last.is_single == is_single => last.up_to_other,
                    _ => openers.len(),
                };
                openers.push(Opener {
                    index,
                    is_single,
                    level,
                    up_to_other,
                });
            } else if is_single {
                found[index] = Some(APOSTROPHE);
            }
        }
    }
    found
}

const fn is_quote(character: char) -> bool {
    matches!(character, '\'' | '"')
}

/// The first character that `pieces` show on their line.
fn first_character(pieces: &[Piece]) -> char {
    let shown = pieces.iter().find_map(|piece| match piece {
        Piece::Text { text, .. } => text.chars().next(),
        Piece::Shown { first, .. } => Some(*first),
        Piece::LineEnd => Some(' '),
        Piece::End(_) => None,
    });
    shown.unwrap_or(' ')
}

/// Whether the `quote` between `last` and `next` may open and may close
/// something.
fn roles(last: char, quote: char, next: char) -> (bool, bool) {
    // The first quote of `1""` stands for inches.
    if quote == '"' && next == '"' && last.is_ascii_digit() {
        return (false, false);
    }
    let (follows_punctuation, precedes_punctuation) = (is_punctuation(last), is_punctuation(next));
    let (follows_space, precedes_space) = (is_whitespace(last), is_whitespace(next));
    let can_open =
        !precedes_space && (!precedes_punctuation || follows_space || follows_punctuation);
    let can_close =
        !follows_space && (!follows_punctuation || precedes_space || precedes_punctuation);
    if can_open && can_close {
        // Between punctuation, but not between the letters of a word.
        (follows_punctuation, precedes_punctuation)
    } else {
        (can_open, can_close)
    }
}

/// The index of the opener that a quote in `level` containers closes: the
/// innermost of its kind, if that is in as many.
fn opener_of(openers: &[Opener], is_single: bool, level: usize) -> Option<usize> {
    let last = openers.last()?;
    let up_to = if last.is_single == is_single {
        openers.len()
    } else {
        last.up_to_other
    };
    let at = up_to.checked_sub(1)?;
    (openers[at].level == level).then_some(at)
}

/// Puts `quotes` in the place of the quotes in `nodes`, one for each in order.
fn replace(nodes: &mut Vec<Inline>, quotes: &mut vec::IntoIter<Option<&'static str>>) {
    let mut replaced = Vec::with_capacity(nodes.len());
    for mut node in std::mem::take(nodes) {
        match &mut node.kind {
            InlineKind::Text(text) if text.contains(is_quote) => {
                push_split(text, node.span.start, quotes, &mut replaced);
                continue;
            }
            InlineKind::Emphasis(content)
            | InlineKind::Strong(content)
            | InlineKind::Strikethrough(content)
            | InlineKind::Span(SpanOfText { content, .. }) => replace(content, quotes),
            InlineKind::Link(link) => replace(&mut link.content, quotes),
            _ => {}
        }
        replaced.push(node);
    }
    *nodes = replaced;
}

/// Adds `text`, which stands at `start`, to `nodes`, with `quotes` in the place
/// of those in it.
fn push_split<'a>(
    text: &'a str,
    start: ZeroBasedPosition,
    quotes: &mut vec::IntoIter<Option<&'static str>>,
    nodes: &mut Vec<Inline<'a>>,
) {
    let mut rest = text;
    let mut start = start;
    // Adds the first `length` bytes of the rest, as `kind` or as they are.
    let mut push = |rest: &mut &'a str, length: usize, kind: Option<InlineKind<'a>>| {
        let (taken, behind) = rest.split_at(length);
        *rest = behind;
        if taken.is_empty() {
            return;
        }
        let end = ZeroBasedPosition {
            column: start.column + taken.chars().count(),
            ..start
        };
        nodes.push(Inline {
            span: ZeroBasedSpan { start, end },
            kind: kind.unwrap_or(InlineKind::Text(taken)),
        });
        start = end;
    };
    let mut kept = 0;
    while let Some(length) = rest[kept..].find(is_quote) {
        let at = kept + length;
        if let Some(quote) = quotes.next().flatten() {
            push(&mut rest, at, None);
            push(&mut rest, 1, Some(InlineKind::Typeset(quote)));
            kept = 0;
        } else {
            kept = at + 1;
        }
    }
    let length = rest.len();
    push(&mut rest, length, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::{abc, read_with, text};
    use crate::{Feature, Options, Syntax, parse_inline};

    /// The outline of `source`, read with curly quotes.
    fn read(source: &str) -> String {
        read_with(source, Syntax::MYST.with(Feature::SmartQuotes))
    }

    #[test]
    fn test_typeset_pairs_quotes_over_markup() {
        // Given / When / Then
        assert_eq!(read("\"a *b* 'c'\""), "{“}a {em b} {‘}c{’}{”}");
        assert_eq!(read("*\"a* b\""), "{em \"a} b\"");
        assert_eq!(read("*\"a***b\"**"), "{em \"a}{strong b\"}");
        assert_eq!(read("[\"a\"](u) it's"), "{link {“}a{”}|u} it{’}s");
        assert_eq!(read_with("\"a\"", Syntax::MYST), "\"a\"");
        let with_spans = Syntax::MYST.with(Feature::SmartQuotes).with(Feature::Span);
        let span = read_with("\"[\"a\"]{.b} c\"", with_spans);
        assert_eq!(span, "{“}{span {“}a{”}}<.b> c{”}");
    }

    #[test]
    fn test_typeset_leaves_what_is_no_prose() {
        // Given
        let source = "`'a'` {b}`'c'` <dd:'e'> ![\"f\"](g \"h\") \\\"i\\\" &quot;j&quot; <k l='m'>";

        // When
        let outline = read(source);

        // Then
        assert_eq!(
            outline,
            "{code 'a'} {role b 'c'} {auto dd:'e'} {image \"f\"|g 'h'} {\\\"}i{\\\"} \
             {&\"}j{&\"} {html <k l='m'>}"
        );
    }

    #[test]
    fn test_typeset_judges_a_quote_by_what_stands_beside_it() {
        // Given
        let cases = [
            ("\"`a`\"", "{“}{code a}{”}"),
            ("b\"![*c*](u)\"", "b\"{image {em c}|u}\""),
            ("a\n\"b\"\nc", "a{soft}{“}b{”}{soft}c"),
            ("1\"\" \"2\"", "1\"\" {“}2{”}"),
            ("\"[^a]\"", "{“}{footnote a}{”}"),
        ];

        // When / Then
        for (source, expected) in cases {
            assert_eq!(read(source), expected, "{source}");
        }
    }

    #[test]
    fn test_typeset_judges_a_quote_by_the_sign_beside_it() {
        // Given
        let syntax = Syntax::MYST
            .with(Feature::SmartQuotes)
            .with(Feature::Replacements);

        // When
        let outline = read_with("a---'b' (c)\"d\"", syntax);

        // Then
        assert_eq!(outline, "a{—}{‘}b{’} {©}{“}d{”}");
    }

    #[test]
    fn test_every_quote_has_its_place() {
        // Given
        let definitions = abc();
        let options = Options {
            syntax: Syntax::MYST.with(Feature::SmartQuotes),
            ..Options::myst(1)
        };

        // When
        let inlines = parse_inline(&text("é 'b' \"c"), &definitions, &options);

        // Then
        let columns: Vec<_> = inlines
            .nodes
            .iter()
            .map(|node| (node.span.start.column, node.span.end.column))
            .collect();
        assert_eq!(columns, [(0, 2), (2, 3), (3, 4), (4, 5), (5, 8)]);
        assert_eq!(inlines.nodes[4].kind, InlineKind::Text(" \"c"));
    }

    #[test]
    fn test_curl_gives_up_at_too_many_openers() {
        // Given
        let open = |count: usize| "\"a ".repeat(count) + "'b'";
        let curled = |text: &str| {
            let quotes = curl(&[Piece::Text { level: 0, text }]);
            quotes.iter().flatten().count()
        };

        // When / Then
        assert_eq!(curled(&open(MAX_OPENERS - 1)), 2);
        assert_eq!(curled(&open(MAX_OPENERS)), 0);
    }

    #[test]
    fn test_first_character_is_looked_for_up_to_the_end_of_the_line() {
        // Given
        let text = |text| Piece::Text { level: 0, text };

        // When / Then
        assert_eq!(first_character(&[Piece::End(0), text("ab")]), 'a');
        assert_eq!(first_character(&[Piece::LineEnd, text("a")]), ' ');
        assert_eq!(first_character(&[]), ' ');
        assert_eq!(first_character(&[shown("é1").expect("text")]), 'é');
        assert_eq!(shown(""), None);
    }

    #[test]
    fn test_roles_are_decided_by_both_sides() {
        // Given / When / Then
        assert_eq!(roles(' ', '"', 'a'), (true, false));
        assert_eq!(roles('a', '"', ' '), (false, true));
        assert_eq!(roles('a', '\'', 'b'), (false, false));
        assert_eq!(roles('(', '"', '('), (true, true));
        assert_eq!(roles('1', '"', '"'), (false, false));
        assert_eq!(roles(' ', '"', ' '), (false, false));
    }

    #[test]
    fn test_opener_of_looks_past_those_of_the_other_kind() {
        // Given
        let opener = |is_single, level, up_to_other| Opener {
            index: 0,
            is_single,
            level,
            up_to_other,
        };
        let openers = [opener(false, 0, 0), opener(true, 1, 1), opener(true, 1, 1)];

        // When / Then
        assert_eq!(opener_of(&openers, true, 1), Some(2));
        assert_eq!(opener_of(&openers, false, 0), Some(0));
        assert_eq!(opener_of(&openers, false, 1), None);
        assert_eq!(opener_of(&openers[..1], true, 0), None);
        assert_eq!(opener_of(&[], true, 0), None);
    }

    #[test]
    fn test_curly_quotes_are_the_english_ones() {
        assert_eq!((curly(true), curly(false)), (["‘", "’"], ["“", "”"]));
        assert!(is_quote('"') && is_quote('\'') && !is_quote('’'));
    }
}
