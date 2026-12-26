//! What becomes of a `[^` that starts no link.

use super::brackets::{Bracket, Opener, Pair, definition, reference};
use super::target::Target;
use crate::inline_tree::ReferenceForm;
use crate::inlines::state::{State, TokenKind};
use crate::inlines::tokenize::read_token;

/// Takes the bracket that may start a footnote off the open ones, and drops
/// those behind it.
pub(super) fn take_footnote_opener(state: &mut State) -> Option<Opener> {
    let index = state.footnote_opener.take()?;
    state.openers.drain(index..).next()
}

/// Reads the footnote that `bracket` starts, and forgets what was read since.
/// Does nothing if it starts none.
pub(super) fn read_footnote(state: &mut State, bracket: Bracket) {
    let Some(end) = bracket.footnote_end else {
        return;
    };
    let start = bracket.content - 1;
    state.go_back(bracket.token, start);
    state.push(end + 1 - start, TokenKind::FootnoteReference);
    if let Some(outer) = state.openers.last_mut() {
        outer.bracket.holds_brackets = true;
        // No link may stand around a footnote either.
        outer.bracket.holds_link = true;
    }
}

/// The definition that the label behind `named` names, or `named` itself if
/// the label is empty. The label starts with the `[` at `state.at`, and is only
/// taken if there is a definition.
pub(super) fn read_label(state: &mut State, named: Pair) -> Option<Target> {
    let open = state.at;
    let label = open + 1..open + 1 + label_length(&state.source[open + 1..])?;
    let target = if label.is_empty() {
        reference(state, named, ReferenceForm::Collapsed)
    } else {
        definition(state, label.clone(), ReferenceForm::Full)
    }?;
    // Its bracket closes it unless it stands within the markup of the label.
    let token = state.tokens.len();
    state.at = label.start;
    while state.at < label.end
        && let Some(byte) = state.byte(state.at)
    {
        read_token(state, byte);
    }
    let is_closed = state.at == label.end;
    state.go_back(token, open);
    is_closed.then(|| {
        state.at = label.end + 1;
        target
    })
}

/// How many bytes of `text` stand before the first `]` without a backslash.
/// `None` if a `[` comes first, which no label of a definition contains.
fn label_length(text: &str) -> Option<usize> {
    let mut is_escaped = false;
    let end = text.bytes().position(|byte| {
        let is_bracket = !is_escaped && matches!(byte, b'[' | b']');
        is_escaped = byte == b'\\' && !is_escaped;
        is_bracket
    })?;
    text[end..].starts_with(']').then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::link::brackets::open;
    use crate::inlines::parse_inline;
    use crate::inlines::test_support::{definitions, outline, text};
    use crate::{Options, Syntax};

    /// What `source` holds where the labels in here have a definition.
    fn with_footnotes(source: &str) -> String {
        let definitions = definitions("[a]: /a\n[^\\]]: /x\n[^c\nd]: /c\n[`^e]: /e\n");
        let text = text(source);
        let inlines = parse_inline(&text, &definitions, &Options::myst(20));
        outline(&inlines)
    }

    #[test]
    fn test_footnotes_are_what_is_no_link() {
        // Given
        let cases = [
            ("a[^b]c", "a{footnote b}c"),
            ("[^b](/u)", "{link ^b|/u}"),
            ("[^b](", "{footnote b}("),
            ("[^b](/u v)", "{footnote b}(/u v)"),
            ("[^b][a]", "{link ^b|/a Full}"),
            ("[^b][]", "{footnote b}[]"),
            ("[^b][x]", "{footnote b}[x]"),
            ("[^b][^d]", "{footnote b}{footnote d}"),
            ("[^c\td]", "{link ^c\td|/c Shortcut}"),
            ("[^c\td][]", "{link ^c\td|/c Collapsed}"),
            ("[^c\td][x]", "{footnote c\td}[x]"),
            ("[a][^b]", "[a]{footnote b}"),
            ("[a][^c\td]", "{link a|/c Full}"),
            ("[a][^b", "{link a|/a Shortcut}[^b"),
            ("![^b](/u)", "{image ^b|/u}"),
            ("![^b]", "!{footnote b}"),
            ("[x [^b] y](/u)", "[x {footnote b} y](/u)"),
            ("![x [^b] y](/u)", "{image x {footnote b} y|/u}"),
            ("[^b c]", "[^b c]"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(with_footnotes(source), expected, "{source:?}");
        }
    }

    #[test]
    fn test_footnotes_end_at_the_first_bracket_whatever_it_stands_in() {
        // Given
        let cases = [
            ("[^\\] *b*", "{footnote \\} {em b}"),
            ("[^\\]](/u)", "{link ^{\\]}|/u}"),
            ("[^`]`b`", "{footnote `}{code b}"),
            ("[^`]b`]c`", "{footnote `}b{code ]c}"),
            ("[^b[c]*d*]", "{footnote b[c}{em d}]"),
            ("[^b[^c] d]", "{footnote b[^c} d]"),
            ("[^b[a](/v)](/u)", "{footnote b[a}(/v)](/u)"),
            ("[a][^\\] [b", "{link a|/a Shortcut}{footnote \\} [b"),
            ("[a][^\\] b]", "[a]{footnote \\} b]"),
            ("[^\\]](/u)[^\\] <b", "{link ^{\\]}|/u}{footnote \\} <b"),
            ("[^<file:b]>c](/u)", "{footnote <file:b}>c](/u)"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(with_footnotes(source), expected, "{source:?}");
        }
    }

    #[test]
    fn test_footnotes_where_this_deviates_from_markdown_it() {
        // Given
        let cases = [
            ("[^b![[^c]](/v)](/u)", "{footnote b![[^c}](/v)](/u)"),
            ("![^b[^c]](/u)", "!{footnote b[^c}](/u)"),
            ("[^\\]][b", "{footnote \\}][b"),
            ("[a][^b[^c] d", "[a]{footnote b[^c} d"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(with_footnotes(source), expected, "{source:?}");
        }
    }

    #[test]
    fn test_read_footnote_forgets_what_was_refused_in_it() {
        // Given
        let definitions = LinkDefinitions::default();
        let source = text("[^a](javascript:x) [^b[c](file:d)");

        // When
        let inlines = parse_inline(&source, &definitions, &Options::myst(20));

        // Then
        assert_eq!(
            outline(&inlines),
            "{footnote a}(javascript:x) {footnote b[c}(file:d)"
        );
        assert_eq!(inlines.refused_destinations, []);
    }

    #[test]
    fn test_read_label_needs_a_definition_and_its_own_bracket() {
        // Given
        let cases = [
            ("[^x][`^e]", "{link ^x|/e Full}"),
            ("[^x][`^e]`]", "{footnote x}[{code ^e]}]"),
            ("[^x][a", "{footnote x}[a"),
            ("[^x][ ]", "{footnote x}[ ]"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(with_footnotes(source), expected, "{source:?}");
        }
    }

    #[test]
    fn test_label_length_ends_at_a_bracket_without_a_backslash() {
        // Given / When / Then
        assert_eq!(label_length("a]b]"), Some(1));
        assert_eq!(label_length("é\\]\\\\]"), Some(6));
        assert_eq!(label_length("a[b]"), None);
        assert_eq!(label_length("a"), None);
    }

    #[test]
    fn test_take_footnote_opener_drops_the_brackets_behind_it() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("[[^a[]", &definitions, Syntax::MYST);
        for _ in 0..3 {
            open(&mut state);
            state.push_text(usize::from(state.at == 2) * 2);
        }
        assert_eq!(state.openers.len(), 3);

        // When
        let opener = take_footnote_opener(&mut state).expect("the second");

        // Then
        assert_eq!(opener.bracket.footnote_end, Some(5));
        assert_eq!((state.openers.len(), state.footnote_opener), (1, None));
        read_footnote(&mut state, opener.bracket);
        assert!(state.openers[0].bracket.holds_link);
        assert_eq!(state.at, 6);
    }
}
