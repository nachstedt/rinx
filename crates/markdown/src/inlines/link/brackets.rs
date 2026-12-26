//! Judging a pair of brackets as it closes.

use std::ops::Range;

use super::footnote::{read_footnote, read_label, take_footnote_opener};
use super::target::{Target, TargetScan, read_target};
use crate::definitions::LinkLabel;
use crate::inline_tree::ReferenceForm;
use crate::inlines::state::{Container, LinkKind, State, Token, TokenKind};
use crate::inlines::{attributes, footnote_ref};
use crate::options::Feature;

/// An opening bracket.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bracket {
    /// The index of its token.
    pub(super) token: usize,
    /// The byte after it.
    pub(super) content: usize,
    /// Whether a `!` stands before it.
    pub(super) follows_bang: bool,
    /// Whether it can start no link, but an image: when a link stands behind it,
    /// other than in an image, or none is read at all.
    pub(super) bars_link: bool,
    /// Whether another pair of brackets stands behind it.
    pub(super) holds_brackets: bool,
    /// The byte of the `]` ending the footnote it starts, if it makes no link.
    pub(super) footnote_end: Option<usize>,
}

/// A pair of brackets.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pair {
    open: Bracket,
    /// The byte of the closing bracket.
    close: usize,
    /// The index of its token.
    close_token: usize,
}

/// An opening bracket whose closing one has not been read.
#[derive(Debug)]
pub(crate) struct Opener {
    pub(super) bracket: Bracket,
    /// The pair right before it, which may have its label here.
    pub(super) label_of: Option<Pair>,
}

impl Bracket {
    /// What the pair it opens may become, if anything: an image, or a link
    /// unless there can be none.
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
        if self.bars_link {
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
pub(crate) fn open(state: &mut State) {
    let follows_bang = state.syntax.has(Feature::Image) && state.rest().starts_with("![");
    if follows_bang || state.rest().starts_with('!') {
        state.push_text(1);
    }
    if state.byte(state.at) == Some(b'[') {
        push_opener(state, follows_bang, None);
    }
}

/// Reads the `[` at `state.at`, which may start the label of `label_of`.
fn push_opener(state: &mut State, follows_bang: bool, label_of: Option<Pair>) {
    let footnote_end = footnote_ref::label_end(state, state.at);
    if footnote_end.is_some() {
        if let Some(opener) = take_footnote_opener(state) {
            read_footnote(state, opener.bracket);
            return;
        }
        state.footnote_opener = Some(state.openers.len());
    }
    let token = state.push(1, TokenKind::Bracket);
    let bracket = Bracket {
        token,
        content: state.at,
        follows_bang,
        bars_link: !state.syntax.has(Feature::Link),
        holds_brackets: false,
        footnote_end,
    };
    state.openers.push(Opener { bracket, label_of });
}

/// Reads the `]` at `state.at`, and what follows it when it ends a link.
pub(crate) fn close(state: &mut State) {
    let close = state.at;
    let close_token = state.push(1, TokenKind::Bracket);
    let Some(Opener { bracket, label_of }) = state.openers.pop() else {
        return;
    };
    let index = state.openers.len();
    state.footnote_opener.take_if(|open| *open == index);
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
        Some(b'[') if bracket.footnote_end.is_some() => {
            (bracket.allowed_kind(), read_label(state, pair))
        }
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
        if !read_span(state, pair) {
            leave_as_text(state, pair);
            read_footnote(state, bracket);
        }
    }
}

/// Makes `pair`, which is neither link nor image, a span if attributes follow it
/// at `state.at` (mdit-py-plugins' rule `span`). Tells whether they do.
fn read_span(state: &mut State, pair: Pair) -> bool {
    // A footnote comes first.
    if !state.syntax.has(Feature::Span) || pair.open.footnote_end.is_some() {
        return false;
    }
    let is_span = state.byte(state.at) == Some(b'{') && attributes::push(state);
    if is_span {
        replace_brackets(state, pair, Container::Span, pair.close..pair.close + 1);
        bar_link(state);
    }
    is_span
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
        state.forget_tokens(label.open.token);
        let is_before = |refused: &Range<usize>| refused.start < label.open.content;
        let kept = state.refused.partition_point(is_before);
        state.refused.truncate(kept);
        make_link(state, named, kind, target);
        return true;
    }
    leave_as_text(state, named);
    false
}

/// Decides about the brackets that never closed, once the whole text is read,
/// and tells whether that was all. Otherwise a footnote was found, and what
/// follows it is to be read again.
pub(crate) fn finish(state: &mut State) -> bool {
    if let Some(opener) = take_footnote_opener(state) {
        if let Some(named) = opener.label_of {
            finish_pair(state, named);
        }
        read_footnote(state, opener.bracket);
        return false;
    }
    while let Some(opener) = state.openers.pop() {
        if let Some(named) = opener.label_of {
            finish_pair(state, named);
        }
    }
    true
}

/// Makes a link of `pair`, which waited for the end of a label that never
/// came, if it is a label itself.
fn finish_pair(state: &mut State, pair: Pair) {
    if let (Some(kind), Some(target)) = (pair.open.allowed_kind(), shortcut(state, pair)) {
        state.at = pair.close + 1;
        make_link(state, pair, kind, target);
    }
}

/// Makes `pair` a link or image that ends at `state.at`.
fn make_link(state: &mut State, pair: Pair, kind: LinkKind, target: Target) {
    let close = pair.close..state.at;
    let target = Box::new(target);
    if kind == LinkKind::Image {
        replace_brackets(state, pair, Container::Image(target), close);
    } else {
        replace_brackets(state, pair, Container::Link(target), close);
        bar_link(state);
    }
}

/// Lets no link stand around what was just read.
fn bar_link(state: &mut State) {
    if let Some(outer) = state.openers.last_mut() {
        outer.bracket.bars_link = true;
    }
}

/// Makes the tokens of `pair` those of `container`, which ends with the
/// bytes `close`.
fn replace_brackets(state: &mut State, pair: Pair, container: Container, close: Range<usize>) {
    let kind = container.kind();
    let mut start = pair.open.content - 1;
    if kind == LinkKind::Image {
        // The `!` was read as the end of the text before.
        start -= 1;
        state.tokens[pair.open.token - 1].range.end = start;
    }
    state.tokens[pair.open.token] = Token {
        range: start..pair.open.content,
        kind: TokenKind::Open(container),
    };
    state.tokens[pair.close_token] = Token {
        range: close,
        kind: TokenKind::Close(kind),
    };
}

/// Tells the brackets around `pair`, which is no link, of a link in it.
fn leave_as_text(state: &mut State, pair: Pair) {
    if let Some(outer) = state.openers.last_mut() {
        outer.bracket.bars_link |= pair.open.bars_link;
    }
}

/// The definition whose label is all that `pair` holds.
fn shortcut(state: &State, pair: Pair) -> Option<Target> {
    reference(state, pair, ReferenceForm::Shortcut)
}

/// The definition whose label is what `pair` holds.
pub(super) fn reference(state: &State, pair: Pair, form: ReferenceForm) -> Option<Target> {
    // No label has brackets in it. Looking such a one up would cost the length
    // of what nested brackets hold at every level.
    if pair.open.holds_brackets {
        return None;
    }
    definition(state, pair.content(), form)
}

/// The definition whose label is written as the bytes `label`.
pub(super) fn definition(
    state: &State,
    label: Range<usize>,
    form: ReferenceForm,
) -> Option<Target> {
    if state.definitions.is_empty() {
        return None;
    }
    let found = LinkLabel::new(&state.source[label.clone()])?;
    Some(Target::Reference {
        definition: state.definitions.get(&found)?,
        form,
        label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::test_support::{abc, definitions, read as outline, read_with};
    use crate::{Options, Syntax};

    fn bracket(follows_bang: bool, bars_link: bool) -> Bracket {
        Bracket {
            token: 0,
            content: 1,
            follows_bang,
            bars_link,
            holds_brackets: false,
            footnote_end: None,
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
            let mut state = State::new(source, &definitions, &Options::myst(1));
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
    fn test_read_span_takes_what_is_no_link() {
        // Given
        let syntax = Syntax::MYST.with(Feature::Span);
        let cases = [
            ("[x]{.b}", "{span x}<.b>"),
            ("[]{}", "{span }"),
            ("![x]{.b}", "!{span x}<.b>"),
            (
                "[*x* [a] `]`]{#b}",
                "{span {em x} {link a|/a Shortcut} {code ]}}<#b>",
            ),
            ("[x [y]{.b} z]{.c}", "{span x {span y}<.b> z}<.c>"),
            // As around a link, there is no link around one.
            ("[x [y]{.b} z](/u)", "[x {span y}<.b> z](/u)"),
            ("![x [y]{.b} z](/u)", "{image x {span y}<.b> z|/u}"),
            ("[*x]{.b}*", "{span *x}<.b>*"),
            ("[x][y]{.b}", "[x]{span y}<.b>"),
            ("[^x]{.b}", "{footnote x}{.b}"),
            ("[x](y z){.b}", "[x](y z){.b}"),
            ("[x]{b}", "[x]{b}"),
            ("[x] {.b}", "[x] {.b}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, syntax), expected, "{source}");
        }
        assert_eq!(outline("[x]{.b}"), "[x]{.b}");
    }

    #[test]
    fn test_bar_link_tells_the_brackets_around() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("[", &definitions, &Options::myst(1));
        bar_link(&mut state);
        open(&mut state);

        // When
        bar_link(&mut state);

        // Then
        assert!(state.openers[0].bracket.bars_link);
    }

    #[test]
    fn test_replace_brackets_takes_the_bang_off_the_text_before() {
        // Given
        let definitions = abc();
        let mut state = State::new("x![a]", &definitions, &Options::myst(1));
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
        let mut state = State::new("[[", &definitions, &Options::myst(1));
        open(&mut state);
        let pair = Pair {
            open: bracket(false, true),
            close: 1,
            close_token: 0,
        };

        // When
        leave_as_text(&mut state, pair);

        // Then
        assert!(state.openers[0].bracket.bars_link);
    }

    #[test]
    fn test_allowed_kind_depends_on_the_bang_and_a_link_inside() {
        // Given
        let kinds = |follows_bang, bars_link| {
            let bracket = bracket(follows_bang, bars_link);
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
        let state = State::new("[a]", &definitions, &Options::myst(1));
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
}
