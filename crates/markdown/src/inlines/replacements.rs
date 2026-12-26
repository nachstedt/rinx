//! Signs for what is written with several characters (markdown-it's core rule
//! `replacements`).
//!
//! markdown-it makes one replacement after the other, each in what the ones
//! before it left. So `?.....` is `?…` first and `?..` in the end. Here the text
//! is read once, and [`find`] says for each place what comes out.

use std::ops::Range;

/// What stands for `text`, which has no markup: the bytes of each piece that is
/// replaced, in order, and what by.
pub(super) fn find(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let is_rare = has_rare(text);
    if !is_rare && !text.contains('(') {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(length) = text[at..].find(is_first) {
        let start = at + length;
        let (before, rest) = text.split_at(start);
        let (end, sign) = match rest.as_bytes()[0] {
            b'?' | b'!' if is_rare => {
                let (replaced, sign) = marks(rest);
                at = start + replaced.end;
                found.extend(sign.map(|sign| (start + replaced.start..at, sign)));
                continue;
            }
            b'(' => abbreviation(rest).unwrap_or((1, None)),
            // What follows has no effect without one of the pairs.
            _ if !is_rare => (1, None),
            b'+' if rest.starts_with("+-") => (2, Some("±")),
            b'.' => row(rest, ".", "…"),
            b',' => row(rest, ",", ","),
            b'-' => dashes(before, rest),
            _ => (1, None),
        };
        at = start + end;
        if let Some(sign) = sign {
            found.push((start..at, sign));
        }
    }
    found
}

/// Whether a replacement may start with `character`. All are ASCII.
const fn is_first(character: char) -> bool {
    matches!(character, '(' | '+' | '.' | ',' | '-' | '?' | '!')
}

/// Whether `text` has anything to replace but `(c)` and the like (`RARE_RE`).
fn has_rare(text: &str) -> bool {
    let mut run = (0, 0);
    text.bytes().any(|byte| {
        let (last, length) = run;
        run = (byte, if byte == last { length + 1 } else { 1 });
        match byte {
            b'-' => last == b'-' || last == b'+',
            b'.' | b',' => last == byte,
            b'?' | b'!' => run.1 >= 4,
            _ => false,
        }
    })
}

/// The length of what `text` starts with, and its sign if it is one of the
/// abbreviations in brackets.
fn abbreviation(text: &str) -> Option<(usize, Option<&'static str>)> {
    let signs = [("(c)", "©"), ("(r)", "®"), ("(tm)", "™")];
    let is_start = |written: &&(&str, &str)| {
        let start = text.get(..written.0.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(written.0))
    };
    let (written, sign) = signs.iter().find(is_start)?;
    Some((written.len(), Some(*sign)))
}

/// How many bytes at the start of `text` are one of `characters`, all ASCII.
fn run(text: &str, characters: &str) -> usize {
    let is_other = |character| !characters.contains(character);
    text.find(is_other).unwrap_or(text.len())
}

/// The length of the row of `character` that `text` starts with, and `sign` if
/// it is one of two or more.
fn row(text: &str, character: &str, sign: &'static str) -> (usize, Option<&'static str>) {
    let length = run(text, character);
    (length, (length > 1).then_some(sign))
}

/// The length of the dashes that `rest` starts with, `before` being what stands
/// before them, and the one dash that they are.
///
/// Three are a long one between anything, and two a short one between two
/// spaces or two other characters.
fn dashes(before: &str, rest: &str) -> (usize, Option<&'static str>) {
    let length = run(rest, "-");
    let is_space = |character: Option<char>| character.is_none_or(is_python_space);
    let is_letter = |character: Option<char>| character.is_none_or(|it| !is_python_space(it));
    let (left, right) = (before.chars().next_back(), rest[length..].chars().next());
    let sign = match length {
        3 => Some("—"),
        2 if is_space(left) && is_space(right) || is_letter(left) && is_letter(right) => Some("–"),
        _ => None,
    };
    (length, sign)
}

/// Whether Python's `\s` matches `character`.
fn is_python_space(character: char) -> bool {
    crate::characters::is_stripped_by_python(character)
}

/// What of the question and exclamation marks that `text` starts with, and of an
/// ellipsis behind them, is replaced: a row of four or more by three, and the
/// ellipsis by two periods. Without a sign, the range is what stays as it is.
///
/// markdown-it takes any mixture of the two for a row, and leaves three of its
/// last character.
fn marks(text: &str) -> (Range<usize>, Option<&'static str>) {
    let length = run(text, "?!");
    let is_question = text.as_bytes()[length - 1] == b'?';
    let behind = &text[length..];
    let periods = match run(behind, ".") {
        // The ellipsis may be written as one.
        0 if behind.starts_with('…') => '…'.len_utf8(),
        1 => 0,
        periods => periods,
    };
    let sign = match (length >= 4, periods > 0, is_question) {
        (true, true, true) => "???..",
        (true, true, false) => "!!!..",
        (true, false, true) => "???",
        (true, false, false) => "!!!",
        // The two are there already.
        (false, true, _) if behind[..periods] == *".." => return (0..length + 2, None),
        (false, true, _) => return (length..length + periods, Some("..")),
        (false, false, _) => return (0..length, None),
    };
    (0..length + periods, Some(sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::read_with;
    use crate::{Feature, Syntax};

    /// `text` with the replacements in it.
    fn replaced(text: &str) -> String {
        let mut result = String::new();
        let mut at = 0;
        for (range, sign) in find(text) {
            result += &text[at..range.start];
            result += sign;
            at = range.end;
        }
        result + &text[at..]
    }

    #[test]
    fn test_find_gives_the_place_of_each_piece() {
        // Given / When / Then
        assert_eq!(
            find("é (c) a...--b"),
            [(3..6, "©"), (8..11, "…"), (11..13, "–")]
        );
        assert_eq!(find("a - b, c. (d)"), []);
        assert_eq!(find(""), []);
    }

    #[test]
    fn test_abbreviation_is_one_in_any_case() {
        // Given / When / Then
        assert_eq!(replaced("(c)(C)(r)(tm)(tM)(cc)(t"), "©©®™™(cc)(t");
        assert_eq!(abbreviation("(é"), None);
    }

    #[test]
    fn test_find_replaces_as_one_step_after_the_other_would() {
        // Given
        let cases = [
            ("+-1 +--a +---b", "±1 ±-a ±–b"),
            (".. ... .....", "… … …"),
            ("?.. !..... ????... ?.", "?.. !.. ???.. ?."),
            ("????? !!! ?!?! !?!?", "??? !!! !!! ???"),
            ("?… !?… --", "?.. !?.. –"),
            ("?…..", "?..…"),
            (",, ,,,", ", ,"),
        ];

        // When / Then
        for (text, expected) in cases {
            assert_eq!(replaced(text), expected, "{text}");
        }
    }

    #[test]
    fn test_dashes_are_long_or_short_by_their_number() {
        // Given
        let cases = [
            ("a---b --- c ---- d", "a—b — c ---- d"),
            ("a--b -- c", "a–b – c"),
            ("--", "–"),
            ("--a b--", "–a b–"),
            ("a-- b --c", "a-- b --c"),
            ("a -", "a -"),
        ];

        // When / Then
        for (text, expected) in cases {
            assert_eq!(replaced(text), expected);
        }
    }

    #[test]
    fn test_has_rare_decides_on_what_only_counts_beside_it() {
        // Given / When / Then
        assert!(
            ["+-", "a..", "????", "!!!!", ",,", "--"]
                .into_iter()
                .all(has_rare)
        );
        assert!(
            !["(c)", "???", "?!?!", "-+", ". .", ""]
                .into_iter()
                .any(has_rare)
        );
        assert_eq!(replaced("?!?! ?…"), "?!?! ?…");
    }

    #[test]
    fn test_run_and_row_count_from_the_start() {
        // Given / When / Then
        assert_eq!((run("..a.", "."), run("é", ".")), (2, 0));
        assert_eq!(row(",,a", ",", ","), (2, Some(",")));
        assert_eq!(row(",a", ",", ","), (1, None));
    }

    #[test]
    fn test_marks_keep_three_and_two_periods() {
        // Given / When / Then
        assert_eq!(marks("???"), (0..3, None));
        assert_eq!(marks("?!?!a"), (0..4, Some("!!!")));
        assert_eq!(marks("?..a"), (0..3, None));
        assert_eq!(marks("?!…a"), (2..5, Some("..")));
        assert_eq!(marks("!!!!..."), (0..7, Some("!!!..")));
    }

    #[test]
    fn test_text_is_replaced_and_nothing_else() {
        // Given
        let source = r"(c) *--* `--` [...](a--b 'c--d') ![(c)](e) <ff:g--h> \-- &#45;- <b c='--'>";

        // When
        let outline = read_with(source, Syntax::MYST.with(Feature::Replacements));

        // Then
        assert_eq!(
            outline,
            "{©} {em {–}} {code --} {link {…}|a--b 'c--d'} {image (c)|e} {auto ff:g--h} \
             {\\-}- {&-}- {html <b c='--'>}"
        );
        assert_eq!(read_with("(c)", Syntax::MYST), "(c)");
    }
}
