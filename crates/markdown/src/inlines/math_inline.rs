//! Math between dollar signs (`math_inline` of the plugin `dollarmath`).

use super::state::{State, TokenKind};
use crate::characters::{is_digit, is_whitespace};
use crate::options::Feature;

/// Reads the math that the `$` at `state.at` starts, and tells whether there
/// is any.
pub(super) fn read(state: &mut State) -> bool {
    let (source, syntax) = (state.source, state.syntax);
    let (before, behind) = (&source[..state.at], &source[state.at + 1..]);
    let has_spaces = syntax.has(Feature::MathSpaces);
    let has_digits = syntax.has(Feature::MathDigits);
    let is_refused = behind.is_empty()
        || !has_spaces && behind.starts_with(is_whitespace)
        || !has_digits && before.ends_with(is_digit)
        || is_escaped(before);
    if is_refused {
        return false;
    }

    let is_double = syntax.has(Feature::DoubleInlineMath) && behind.starts_with('$');
    let marker = if is_double { "$$" } else { "$" };
    let start = state.at + marker.len();
    let Some(length) = length_up_to(marker, &source[start..]) else {
        return false;
    };
    let (content, closing) = source[start..].split_at(length);
    let is_refused = content.is_empty()
        // As in the original, only the outer of two `$` counts here.
        || !has_spaces && !is_double && content.ends_with(is_whitespace)
        || !has_digits && closing[marker.len()..].starts_with(is_digit);
    if is_refused {
        return false;
    }
    state.push(length + 2 * marker.len(), TokenKind::Math(marker.len()));
    true
}

/// How many bytes of `text` stand before the first `marker` that no backslash
/// escapes.
fn length_up_to(marker: &str, text: &str) -> Option<usize> {
    let dollars = text.match_indices('$').map(|(at, _)| at);
    let mut free = dollars.filter(|&at| !is_escaped(&text[..at]));
    free.find(|&at| text[at..].starts_with(marker))
}

/// Whether what follows `before` stands behind a backslash that is not escaped
/// itself.
fn is_escaped(before: &str) -> bool {
    let backslashes = before.bytes().rev().take_while(|&byte| byte == b'\\');
    backslashes.count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Syntax;
    use crate::inlines::test_support::{read as outline_of, read_with};

    const STRICT: Syntax = Syntax::MYST.with(Feature::InlineMath);
    const MATH: Syntax = STRICT.with(Feature::MathSpaces).with(Feature::MathDigits);

    #[test]
    fn test_read_takes_anything_up_to_the_next_dollar() {
        // Given
        let cases = [
            ("a $b$ c", "a {math b} c"),
            ("$ a\n b $", "{math  a\n b }"),
            ("$5 and $10", "{math 5 and }10"),
            ("$a$$b$", "{math a}{math b}"),
            ("$$a$$", "${math a}$"),
            ("$a\\$b$", "{math a\\$b}"),
            ("$a\\\\$b$", "{math a\\\\}b$"),
            ("\\$a$", "{\\$}a$"),
            ("\\\\$a$", "{\\\\}{math a}"),
            ("$*a*$ *b$c*d$*", "{math *a*} {em b{math c*d}}"),
            ("[a$](/u)$", "[a{math ](/u)}"),
            ("[$a$](/u)", "{link {math a}|/u}"),
            ("`$`a$", "{code $}a$"),
            ("$a`$`", "{math a`}`"),
            ("$", "$"),
            ("$$", "$$"),
            ("$a", "$a"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, MATH), expected, "{source}");
        }
        assert_eq!(outline_of("$a$"), "$a$");
    }

    #[test]
    fn test_read_without_spaces_and_digits() {
        // Given
        let cases = [
            ("$5 and $10", "$5 and $10"),
            ("$ a$", "$ a$"),
            ("$a\u{a0}$ b$", "$a\u{a0}$ b$"),
            ("1$a$", "1$a$"),
            ("²$a$", "²$a$"),
            ("$a$1", "$a$1"),
            ("$1$", "{math 1}"),
            ("é$a$é", "é{math a}é"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, STRICT), expected, "{source}");
        }
    }

    #[test]
    fn test_read_of_two_dollars() {
        // Given
        let lenient = MATH.with(Feature::DoubleInlineMath);
        let strict = STRICT.with(Feature::DoubleInlineMath);
        let cases = [
            ("a $$b$c$$ d", "a {display b$c} d"),
            ("$$a\\$$$ b", "{display a\\$} b"),
            ("$$a$", "${math a}"),
            ("$$$$", "$$$$"),
            ("$a$", "{math a}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, lenient), expected, "{source}");
        }
        assert_eq!(read_with("$$ a $$", strict), "{display  a }");
        assert_eq!(read_with("$$a$$1", strict), "${math a}$1");
    }

    #[test]
    fn test_length_up_to_skips_what_is_escaped() {
        // Given / When / Then
        assert_eq!(length_up_to("$", "a\\$b$"), Some(4));
        assert_eq!(length_up_to("$$", "a$b$$"), Some(3));
        assert_eq!(length_up_to("$$", "a\\$$$"), Some(3));
        assert_eq!(length_up_to("$$", "a$"), None);
    }

    #[test]
    fn test_is_escaped_behind_an_odd_number_of_backslashes() {
        // Given
        let cases = [("", false), ("\\", true), ("\\\\", false), ("a\\", true)];

        for (before, expected) in cases {
            // When / Then
            assert_eq!(is_escaped(before), expected, "{before}");
        }
    }
}
