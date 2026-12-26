//! Links and images (markdown-it's `link`, `image` and `parse_link_label`).
//!
//! markdown-it looks for the closing bracket at each opening one, which reads
//! nested brackets again and again. Here the text is read once, with the open
//! brackets on a stack, and a pair is judged when it closes. The outcome is the
//! same: whatever is inside a pair was judged before it.
//!
//! One decision has to wait. `[a][` is a reference to `a` if the second bracket
//! never closes, and otherwise depends on the label in it. So the second
//! bracket remembers the first pair.
//!
//! # Deviations from markdown-it
//!
//! - After `[a](`, when no destination follows, only a reference to `a` is
//!   tried. markdown-it looks for a label behind the character it failed at:
//!   in `[a](b c[d]` it takes `[d]` for one, and `(b c` is lost.
//! - In `![[a](](b)` the description holds a reference to `a`. markdown-it reads
//!   a description again by itself, and there the text ends after `(`, for
//!   which see [`TargetScan::EndOfText`].
//! - Brackets nested any number of times are read alike. markdown-it gives up
//!   at a depth of 20 (`maxNesting`) and may miss links in there; here only the
//!   tree is limited.

use std::ops::Range;
use std::rc::Rc;

use super::state::{LinkKind, State, Token, TokenKind};
use crate::definitions::{LinkDefinition, LinkLabel};
use crate::inline_tree::ReferenceForm;
use crate::link_syntax::{ScannedDestination, TitleScan, parse_link_destination, parse_link_title};

/// Where a link leads, with places as bytes of the text.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// In parentheses.
    Inline {
        destination: Option<Written>,
        /// The title, unless it is empty.
        title: Option<Written>,
    },
    /// Through a link definition.
    Reference {
        definition: Rc<LinkDefinition>,
        form: ReferenceForm,
        label: Range<usize>,
    },
}

/// A part of a link, unescaped, and where it is written with its delimiters.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) text: String,
    pub(super) range: Range<usize>,
}

/// An opening bracket.
#[derive(Debug, Clone, Copy)]
struct Bracket {
    /// The index of its token.
    token: usize,
    /// The byte after it.
    content: usize,
    /// Whether a `!` stands before it.
    follows_bang: bool,
    /// Whether a link stands behind it, other than in an image.
    holds_link: bool,
    /// Whether another pair of brackets stands behind it.
    holds_brackets: bool,
}

/// A pair of brackets.
#[derive(Debug, Clone, Copy)]
struct Pair {
    open: Bracket,
    /// The byte of the closing bracket.
    close: usize,
    /// The index of its token.
    close_token: usize,
}

/// An opening bracket whose closing one has not been read.
#[derive(Debug)]
pub(super) struct Opener {
    bracket: Bracket,
    /// The pair right before it, which may have its label here.
    label_of: Option<Pair>,
}

impl Bracket {
    /// What the pair it opens may become, if anything: an image, or a link
    /// unless there is one inside.
    const fn allowed_kind(self) -> Option<LinkKind> {
        if self.follows_bang {
            Some(LinkKind::Image)
        } else {
            self.allowed_link()
        }
    }

    /// Like [`allowed_kind`](Self::allowed_kind), for a pair that cannot be an
    /// image: the `!` is text then.
    const fn allowed_link(self) -> Option<LinkKind> {
        if self.holds_link {
            None
        } else {
            Some(LinkKind::Link)
        }
    }
}

impl Pair {
    /// The bytes between the brackets.
    const fn content(self) -> Range<usize> {
        self.open.content..self.close
    }
}

/// Reads the `[` or `!` at `state.at`.
pub(super) fn open(state: &mut State) {
    let follows_bang = state.rest().starts_with("![");
    if follows_bang || state.rest().starts_with('!') {
        state.push_text(1);
    }
    if state.byte(state.at) == Some(b'[') {
        push_opener(state, follows_bang, None);
    }
}

/// Reads the `[` at `state.at`, which may start the label of `label_of`.
fn push_opener(state: &mut State, follows_bang: bool, label_of: Option<Pair>) {
    let token = state.push(1, TokenKind::Bracket);
    let bracket = Bracket {
        token,
        content: state.at,
        follows_bang,
        holds_link: false,
        holds_brackets: false,
    };
    state.openers.push(Opener { bracket, label_of });
}

/// Reads the `]` at `state.at`, and what follows it when it ends a link.
pub(super) fn close(state: &mut State) {
    let close = state.at;
    let close_token = state.push(1, TokenKind::Bracket);
    let Some(Opener { bracket, label_of }) = state.openers.pop() else {
        return;
    };
    if let Some(outer) = state.openers.last_mut() {
        outer.bracket.holds_brackets = true;
    }
    let pair = Pair {
        open: bracket,
        close,
        close_token,
    };
    if let Some(named) = label_of
        && close_label(state, named, pair)
    {
        return;
    }

    let (kind, target) = match state.byte(state.at) {
        Some(b'(') => match read_target(state.source, state.at + 1) {
            TargetScan::Found { target, end } => {
                state.at = end;
                (bracket.allowed_kind(), Some(target))
            }
            TargetScan::None => (bracket.allowed_link(), shortcut(state, pair)),
            TargetScan::Refused(destination) => {
                if bracket.allowed_kind().is_some() {
                    state.refuse(destination);
                }
                (bracket.allowed_link(), shortcut(state, pair))
            }
            TargetScan::EndOfText => (None, None),
        },
        Some(b'[') if bracket.allowed_kind().is_some() => {
            push_opener(state, false, Some(pair));
            return;
        }
        _ => (bracket.allowed_kind(), shortcut(state, pair)),
    };
    if let (Some(kind), Some(target)) = (kind, target) {
        make_link(state, pair, kind, target);
    } else {
        state.at = close + 1;
        leave_as_text(state, pair);
    }
}

/// Makes `named` a link or image if `label`, the pair of brackets after it, is
/// the label of a definition or empty. Tells whether it is.
fn close_label(state: &mut State, named: Pair, label: Pair) -> bool {
    let (form, labelled) = if label.content().is_empty() {
        (ReferenceForm::Collapsed, named)
    } else {
        (ReferenceForm::Full, label)
    };
    let target = reference(state, labelled, form);
    if let (Some(kind), Some(target)) = (named.open.allowed_kind(), target) {
        // What was read as the content of the brackets is a label.
        state.tokens.truncate(label.open.token);
        let is_before = |refused: &Range<usize>| refused.start < label.open.content;
        let kept = state.refused.partition_point(is_before);
        state.refused.truncate(kept);
        make_link(state, named, kind, target);
        return true;
    }
    leave_as_text(state, named);
    false
}

/// Makes a link of each pair that waits for the end of a label which never
/// came, once the whole text is read.
pub(super) fn finish(state: &mut State) {
    while let Some(opener) = state.openers.pop() {
        let Some(pair) = opener.label_of else {
            continue;
        };
        if let (Some(kind), Some(target)) = (pair.open.allowed_kind(), shortcut(state, pair)) {
            let close = pair.close..pair.close + 1;
            replace_brackets(state, pair, kind, target, close);
        }
    }
}

/// Makes `pair` a link or image that ends at `state.at`.
fn make_link(state: &mut State, pair: Pair, kind: LinkKind, target: Target) {
    let close = pair.close..state.at;
    replace_brackets(state, pair, kind, target, close);
    if let (LinkKind::Link, Some(outer)) = (kind, state.openers.last_mut()) {
        outer.bracket.holds_link = true;
    }
}

/// Makes the tokens of `pair` those of a link or image, which ends with the
/// bytes `close`.
fn replace_brackets(
    state: &mut State,
    pair: Pair,
    kind: LinkKind,
    target: Target,
    close: Range<usize>,
) {
    let mut start = pair.open.content - 1;
    if kind == LinkKind::Image {
        // The `!` was read as the end of the text before.
        start -= 1;
        state.tokens[pair.open.token - 1].range.end = start;
    }
    state.tokens[pair.open.token] = Token {
        range: start..pair.open.content,
        kind: TokenKind::Open(kind, Box::new(target)),
    };
    state.tokens[pair.close_token] = Token {
        range: close,
        kind: TokenKind::Close,
    };
}

/// Tells the brackets around `pair`, which is no link, of a link in it.
fn leave_as_text(state: &mut State, pair: Pair) {
    if let Some(outer) = state.openers.last_mut() {
        outer.bracket.holds_link |= pair.open.holds_link;
    }
}

/// The definition whose label is all that `pair` holds.
fn shortcut(state: &State, pair: Pair) -> Option<Target> {
    reference(state, pair, ReferenceForm::Shortcut)
}

/// The definition whose label is what `pair` holds.
fn reference(state: &State, pair: Pair, form: ReferenceForm) -> Option<Target> {
    // No label has brackets in it. Looking such a one up would cost the length
    // of what nested brackets hold at every level.
    if pair.open.holds_brackets || state.definitions.is_empty() {
        return None;
    }
    let label = LinkLabel::new(&state.source[pair.content()])?;
    Some(Target::Reference {
        definition: Rc::clone(state.definitions.get(&label)?),
        form,
        label: pair.content(),
    })
}

/// What [`read_target`] found.
#[derive(Debug, PartialEq, Eq)]
enum TargetScan {
    /// A destination in parentheses, and the byte after the closing one.
    Found { target: Target, end: usize },
    /// The same, but no link may lead to the destination, which is written as
    /// these bytes.
    Refused(Range<usize>),
    /// Something else.
    None,
    /// The text ends after the parenthesis. markdown-it then does not even take
    /// the text in the brackets for a label.
    EndOfText,
}

/// Reads the destination and title that start behind a parenthesis at byte
/// `start` of `text`. Both may be missing.
fn read_target(text: &str, start: usize) -> TargetScan {
    let start = skip_spaces(text, start);
    if start == text.len() {
        return TargetScan::EndOfText;
    }
    let (mut destination, mut title) = (None, None);
    let mut end = start;
    let mut refused = None;
    if let Some(ScannedDestination {
        end: destination_end,
        destination: found,
        is_allowed,
    }) = parse_link_destination(text, start)
    {
        if !is_allowed {
            refused = Some(start..destination_end);
        }
        destination = Some(Written {
            text: found,
            range: start..destination_end,
        });
        end = skip_spaces(text, destination_end);
        if end > destination_end
            && let TitleScan::Closed {
                end: title_end,
                title: found,
            } = parse_link_title(text, end)
        {
            title = Some(Written {
                text: found,
                range: end..title_end,
            })
            .filter(|title| !title.text.is_empty());
            end = skip_spaces(text, title_end);
        }
    }
    if text.as_bytes().get(end) != Some(&b')') {
        return TargetScan::None;
    }
    if let Some(destination) = refused {
        return TargetScan::Refused(destination);
    }
    TargetScan::Found {
        target: Target::Inline { destination, title },
        end: end + 1,
    }
}

/// The first byte from `at` on that is neither a space, a tab nor a line
/// ending.
fn skip_spaces(text: &str, at: usize) -> usize {
    text.len() - text[at..].trim_start_matches([' ', '\t', '\n']).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::test_support::{abc, definitions, read as outline};

    fn bracket(follows_bang: bool, holds_link: bool) -> Bracket {
        Bracket {
            token: 0,
            content: 1,
            follows_bang,
            holds_link,
            holds_brackets: false,
        }
    }

    #[test]
    fn test_open_reads_a_bang_as_text_unless_a_bracket_follows() {
        // Given / When / Then
        assert_eq!(outline("a![b](c)"), "a{image b|c}");
        assert_eq!(outline("a!b! [b](c)!"), "a!b! {link b|c}!");
        assert_eq!(outline(r"!\[a]"), r"!{\[}a]");
    }

    #[test]
    fn test_close_reads_inline_links() {
        // Given
        let cases = [
            ("[x](/u)", "{link x|/u}"),
            ("[](</u v> 't')", "{link |/u v 't'}"),
            ("[x](\n/u\n\"t\"\n)", "{link x|/u 't'}"),
            ("[x]()", "{link x|}"),
            ("[x](/u '')", "{link x|/u}"),
            ("[x](/u't')", "{link x|/u't'}"),
            ("[x](/u t)", "[x](/u t)"),
            ("[x](<u>'t')", "[x]({html <u>}'t')"),
            ("[x] (/u)", "[x] (/u)"),
            ("[x](javascript:y)", "[x](javascript:y)"),
            ("x](/u)", "x](/u)"),
            ("[`]`](/u)", "{link {code ]}|/u}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_close_reads_references() {
        // Given
        let cases = [
            ("[a]", "{link a|/a Shortcut}"),
            ("[ B ]", "{link  B |/b 'B' Shortcut}"),
            ("[x][a]", "{link x|/a Full}"),
            ("[*a*][a]", "{link {em a}|/a Full}"),
            ("[a][]", "{link a|/a Collapsed}"),
            ("[x][]", "[x][]"),
            ("[x]", "[x]"),
            ("[a]: x", "{link a|/a Shortcut}: x"),
            ("![x][a]", "{image x|/a Full}"),
            ("![a]", "{image a|/a Shortcut}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_close_falls_back_to_a_reference_after_a_parenthesis() {
        // Given — an image does not, as in markdown-it, but a link after `!`
        let cases = [
            ("[a](x y)", "{link a|/a Shortcut}(x y)"),
            ("![a](x y)", "!{link a|/a Shortcut}(x y)"),
            ("[a](", "[a]("),
            (
                "[a](x y[b]",
                "{link a|/a Shortcut}(x y{link b|/b 'B' Shortcut}",
            ),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_close_notes_refused_destinations() {
        // Given — in a link that is none anyway, and in a label, nothing is lost
        let cases = [
            ("[x](file:///a)", "file:///a"),
            ("![x](data:text/html,y 't')", "data:text/html,y"),
            ("[a](<javascript:x>)", "<javascript:x>"),
            ("[<vbscript:x>](file:a)", "<vbscript:x> file:a"),
            ("[x](file:a b)", ""),
            ("[[a]](file:a)", ""),
            ("[x][file:a]", ""),
            ("[x][<file:b>]", ""),
            ("[x][<file:c>]", "<file:c>"),
        ];
        let definitions = definitions("[a]: /a\n[<file:b>]: /b");

        for (source, expected) in cases {
            // When
            let mut state = State::new(source, &definitions);
            crate::inlines::tokenize::tokenize(&mut state);

            // Then
            let refused: Vec<_> = state.refused.into_iter().map(|at| &source[at]).collect();
            assert_eq!(refused.join(" "), expected, "{source}");
        }
    }

    #[test]
    fn test_close_label_decides_about_the_pair_before() {
        // Given
        let cases = [
            ("[a][x]", "[a][x]"),
            ("[x][a][b]", "{link x|/a Full}{link b|/b 'B' Shortcut}"),
            ("[x][y][a]", "[x]{link y|/a Full}"),
            ("[a][x](/u)", "[a]{link x|/u}"),
            ("[a][[b]]", "[a][{link b|/b 'B' Shortcut}]"),
            ("[a][ ]", "[a][ ]"),
            ("[x][`a]`]", "[x][{code a]}]"),
            ("![x][y](/u)", "![x]{link y|/u}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_finish_takes_the_pair_before_an_open_bracket_for_a_label() {
        // Given / When / Then
        assert_eq!(outline("[a][x"), "{link a|/a Shortcut}[x");
        assert_eq!(
            outline("![a][[b][x"),
            "{image a|/a Shortcut}[{link b|/b 'B' Shortcut}[x"
        );
        assert_eq!(outline("[x][a"), "[x][a");
    }

    #[test]
    fn test_make_link_allows_no_link_in_a_link_but_in_an_image() {
        // Given
        let cases = [
            ("[x [a] y](/u)", "[x {link a|/a Shortcut} y](/u)"),
            ("[x [y [a]] z](/u)", "[x [y {link a|/a Shortcut}] z](/u)"),
            ("[x [y] z](/u)", "{link x [y] z|/u}"),
            ("![x [a] y](/u)", "{image x {link a|/a Shortcut} y|/u}"),
            (
                "[![[a]](/u)](/v)",
                "{link {image {link a|/a Shortcut}|/u}|/v}",
            ),
            ("[[a][x]](/u)", "{link [a][x]|/u}"),
            (
                "[[a][]][b]",
                "[{link a|/a Collapsed}]{link b|/b 'B' Shortcut}",
            ),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_replace_brackets_takes_the_bang_off_the_text_before() {
        // Given
        let definitions = abc();
        let mut state = State::new("x![a]", &definitions);
        crate::inlines::tokenize::tokenize(&mut state);

        // When
        let ranges: Vec<_> = state
            .tokens
            .iter()
            .map(|token| token.range.clone())
            .collect();

        // Then
        assert_eq!(ranges, [0..1, 1..3, 3..4, 4..5]);
    }

    #[test]
    fn test_leave_as_text_tells_the_brackets_around() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("[[", &definitions);
        open(&mut state);
        let pair = Pair {
            open: bracket(false, true),
            close: 1,
            close_token: 0,
        };

        // When
        leave_as_text(&mut state, pair);

        // Then
        assert!(state.openers[0].bracket.holds_link);
    }

    #[test]
    fn test_allowed_kind_depends_on_the_bang_and_a_link_inside() {
        // Given
        let kinds = |follows_bang, holds_link| {
            let bracket = bracket(follows_bang, holds_link);
            (bracket.allowed_kind(), bracket.allowed_link())
        };

        // When / Then
        let (link, image) = (Some(LinkKind::Link), Some(LinkKind::Image));
        assert_eq!(kinds(false, false), (link, link));
        assert_eq!(kinds(false, true), (None, None));
        assert_eq!(kinds(true, false), (image, link));
        assert_eq!(kinds(true, true), (image, None));
    }

    #[test]
    fn test_reference_ignores_labels_with_brackets_in_them() {
        // Given
        let definitions = abc();
        let state = State::new("[a]", &definitions);
        let pair = |holds_brackets| Pair {
            open: Bracket {
                holds_brackets,
                ..bracket(false, false)
            },
            close: 2,
            close_token: 2,
        };

        // When / Then
        assert!(shortcut(&state, pair(false)).is_some());
        assert_eq!(reference(&state, pair(true), ReferenceForm::Full), None);
    }

    #[test]
    fn test_read_target_knows_where_each_part_stands() {
        // Given
        let written = |text: &str, range| {
            Some(Written {
                text: text.to_string(),
                range,
            })
        };

        // When
        let found = read_target("( <u> 't' )x", 1);

        // Then
        let target = Target::Inline {
            destination: written("u", 2..5),
            title: written("t", 6..9),
        };
        assert_eq!(found, TargetScan::Found { target, end: 11 });
        assert_eq!(read_target("( ", 1), TargetScan::EndOfText);
        assert_eq!(read_target("(<file:a> 't')", 1), TargetScan::Refused(1..9));
        assert_eq!(read_target("(file:a b)", 1), TargetScan::None);
        assert_eq!(read_target("(a", 1), TargetScan::None);
        assert_eq!(read_target("(a 'b)", 1), TargetScan::None);
    }

    #[test]
    fn test_skip_spaces_stops_at_other_characters() {
        // Given / When / Then
        assert_eq!(skip_spaces("a \t\nb", 1), 4);
        assert_eq!(skip_spaces("a\u{a0}", 1), 1);
        assert_eq!(skip_spaces("a", 1), 1);
    }
}
