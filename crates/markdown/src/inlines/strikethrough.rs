//! `~~struck text~~`, and `~struck text~` where that is allowed.

use std::ops::Range;

use super::balance_pairs::{Delimiter, Marker};
use super::emphasis::{Effect, Flanks, Role};
use super::state::{State, TokenKind};
use crate::options::Feature;

/// Reads the run of `~` at `state.at`.
pub(super) fn read(state: &mut State) {
    let run = state.rest().bytes().take_while(|&byte| byte == b'~');
    let length = run.count();
    let strikes = if state.syntax.has(Feature::SingleTilde) {
        length <= 2
    } else {
        length >= 2
    };
    if strikes {
        state.push(length, TokenKind::Delimiters);
    } else {
        state.push_text(length);
    }
}

/// The delimiters of the run `range`, each with its place in the run. Without
/// one that is alone in it, they are two characters each.
pub(super) fn delimiters(
    range: &Range<usize>,
    flanks: Flanks,
) -> impl Iterator<Item = (usize, Delimiter)> {
    let (first, width) = match range.len() {
        1 => (0, 1),
        length => (length % 2, 2),
    };
    let start = range.start;
    (first..range.len()).step_by(width).map(move |offset| {
        let delimiter = Delimiter {
            marker: Marker::Tilde,
            at: start + offset,
            width,
            run_length: 0,
            opens: flanks.can_open(Marker::Tilde),
            closes: flanks.can_close(Marker::Tilde),
            behind_one: first == 1 && offset == first,
            closer: None,
        };
        (offset, delimiter)
    })
}

/// Writes to `roles` what the paired `delimiters` of `~` do. `places` has the
/// index in `roles` of the first character of each.
///
/// The `~` left over in a run of an odd number stands before the others. Behind
/// a struck text it is no part of it, so that it goes behind those that end
/// one, `~~a~~~` being a struck `a` and a `~`.
pub(super) fn assign(delimiters: &[Delimiter], places: &[usize], roles: &mut [Role]) {
    let mut closing = vec![false; delimiters.len()];
    for (index, opener) in delimiters.iter().enumerate() {
        let Some(closer) = opener.closer.filter(|_| opener.marker == Marker::Tilde) else {
            continue;
        };
        // What starts with one does not end with two.
        if delimiters[closer].width == opener.width {
            closing[closer] = true;
            let effect = effect(opener);
            write(roles, places[index], effect, Role::Open(effect));
        }
    }
    // How many characters the delimiters of a run move to the front. Those that
    // close stand first in it: what one finds no opener for, no later one does.
    let mut moved = 0;
    for (index, closer) in delimiters.iter().enumerate() {
        let goes_on = index > 0 && closer.follows(&delimiters[index - 1]);
        if !goes_on {
            moved = usize::from(closer.behind_one);
        }
        if closing[index] {
            let effect = effect(closer);
            write(roles, places[index] - moved, effect, Role::Close(effect));
        }
    }
}

/// What a pair of delimiters as wide as `delimiter` does.
const fn effect(delimiter: &Delimiter) -> Effect {
    if delimiter.width == 1 {
        Effect::StruckByOne
    } else {
        Effect::StruckByTwo
    }
}

/// Gives the characters of a delimiter with `effect` the role `role`, the first
/// of them that at `place` in `roles`.
fn write(roles: &mut [Role], place: usize, effect: Effect, role: Role) {
    roles[place] = role;
    if effect.width() == 2 {
        roles[place + 1] = Role::Second;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::test_support::{read as plain, read_with, tokens_with};
    use crate::inlines::tokenize::tokenize;
    use crate::options::Syntax;

    const TWO: Syntax = Syntax::MYST.with(Feature::Strikethrough);
    const ONE: Syntax = TWO.with(Feature::SingleTilde);

    #[test]
    fn test_text_between_two_tildes_is_struck() {
        // Given
        let cases = [
            ("~~a~~", "{s a}"),
            ("~a~", "~a~"),
            ("a~~b~~c", "a{s b}c"),
            ("~~a *b~~ c*", "{s a *b} c*"),
            ("*a ~~b* c~~", "{em a ~~b} c~~"),
            ("~~~~a~~~~", "{s {s a}}"),
            ("~~ a ~~", "~~ a ~~"),
            ("[~~a](u)~~", "{link ~~a|u}~~"),
            ("~~[a](u)~~", "{s {link a|u}}"),
            (r"~~a\~~~", r"{s a{\~}}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, TWO), expected, "{source}");
        }
        assert_eq!(plain("~~a~~"), "~~a~~");
    }

    #[test]
    fn test_the_odd_tilde_stands_outside() {
        // Given
        let cases = [
            ("~~~a~~~", "~{s a}~"),
            ("~~a~~~", "{s a}~"),
            ("~~~~a~~~~~", "{s {s a}}~"),
            ("~~a~~~~~b~~", "{s a}~{s b}"),
            ("~~~a", "~~~a"),
            ("a~~~~~b", "a~~~~~b"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, TWO), expected, "{source}");
        }
    }

    #[test]
    fn test_one_tilde_strikes_where_that_is_allowed() {
        // Given
        let cases = [
            ("~a~ ~~b~~", "{s a} {s b}"),
            ("~a~~", "~a~~"),
            ("~~~a~~~", "~~~a~~~"),
            ("~~a ~b~ c~~", "{s a {s b} c}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, ONE), expected, "{source}");
        }
    }

    #[test]
    fn test_read_takes_runs_that_may_strike() {
        // Given
        let runs = |syntax| {
            tokens_with("~ ~~ ~~~", syntax, |token| {
                token.kind == TokenKind::Delimiters
            })
        };

        // When / Then
        assert_eq!(runs(TWO), ["~~", "~~~"]);
        assert_eq!(runs(ONE), ["~", "~~"]);
    }

    #[test]
    fn test_delimiters_are_two_wide_behind_an_odd_one() {
        // Given — the flanks of a run between spaces
        let definitions = LinkDefinitions::default();
        let options = crate::Options {
            syntax: TWO,
            ..crate::Options::myst(1)
        };
        let mut state = State::new("~~~~~", &definitions, &options);
        tokenize(&mut state);
        let flanks = crate::inlines::emphasis::flanks(state.source, &state.tokens, 0);

        // When
        let of = |range: Range<usize>| {
            let found = delimiters(&range, flanks);
            let found = found.map(|(offset, it)| (offset, it.at, it.width, it.behind_one));
            found.collect::<Vec<_>>()
        };

        // Then
        assert_eq!(of(3..4), [(0, 3, 1, false)]);
        assert_eq!(of(3..7), [(0, 3, 2, false), (2, 5, 2, false)]);
        assert_eq!(of(3..8), [(1, 4, 2, true), (3, 6, 2, false)]);
    }

    #[test]
    fn test_assign_moves_what_closes_before_the_odd_tilde() {
        // Given — `~~a~~~`
        let delimiter = |at, behind_one, closer| Delimiter {
            marker: Marker::Tilde,
            at,
            width: 2,
            run_length: 0,
            opens: true,
            closes: true,
            behind_one,
            closer,
        };
        let pair = [delimiter(0, false, Some(1)), delimiter(4, true, None)];
        let mut roles = [Role::Text; 5];

        // When
        assign(&pair, &[0, 3], &mut roles);

        // Then
        let struck = Effect::StruckByTwo;
        let expected = [
            Role::Open(struck),
            Role::Second,
            Role::Close(struck),
            Role::Second,
            Role::Text,
        ];
        assert_eq!(roles, expected);
        assert_eq!(effect(&pair[0]), struck);
    }

    #[test]
    fn test_write_gives_the_second_character_none_of_its_own() {
        // Given
        let mut roles = [Role::Text; 3];

        // When
        write(
            &mut roles,
            0,
            Effect::StruckByOne,
            Role::Open(Effect::StruckByOne),
        );
        write(
            &mut roles,
            1,
            Effect::StruckByTwo,
            Role::Close(Effect::StruckByTwo),
        );

        // Then
        assert_eq!(roles[2], Role::Second);
        assert_eq!(roles[1], Role::Close(Effect::StruckByTwo));
    }
}
