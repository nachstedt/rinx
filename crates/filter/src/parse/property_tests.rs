//! Properties over arbitrary input: a filter is whatever an author typed,
//! half-written included.

use super::*;
use proptest::prelude::*;

/// Text made of the tokens the grammar turns on, so the cases reach past the
/// first operand.
fn filter_like() -> impl Strategy<Value = String> {
    let token = prop::sample::select(vec![
        "a",
        "b",
        "\"x\"",
        "'",
        "\"",
        "\\",
        "5",
        "-",
        "-1",
        "99999999999999999999",
        "True",
        "None",
        "and",
        "or",
        "not",
        "in",
        "is",
        "==",
        "!=",
        "(",
        ")",
        ".",
        "startswith",
        "é",
    ]);
    prop::collection::vec(token, 0..30).prop_map(|tokens| tokens.join(" "))
}

proptest! {
    #[test]
    fn test_parse_filter_answers_any_tokens(input in filter_like()) {
        // When
        let result = parse_filter(&input);

        // Then — an expression, or an error pointing into the input
        if let Err(error) = result {
            prop_assert!(error.offset <= input.chars().count(), "{error:?}");
        }
    }

    #[test]
    fn test_parse_filter_answers_any_text(input in "\\PC{0,60}") {
        // When
        let result = parse_filter(&input);

        // Then
        if let Err(error) = result {
            prop_assert!(error.offset <= input.chars().count(), "{error:?}");
        }
    }
}
