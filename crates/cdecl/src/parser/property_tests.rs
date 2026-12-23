//! Properties over arbitrary input: a signature is whatever an author typed,
//! half-written included.

use super::*;
use proptest::prelude::*;

/// Text made of the tokens a declaration turns on, so the cases reach
/// declarators, parameter lists and initialisers rather than plain prose.
fn declaration_like() -> impl Strategy<Value = String> {
    let tokens = prop::sample::select(vec![
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "*",
        ",",
        ":",
        "=",
        "...",
        ".",
        ";",
        "'",
        "\"",
        "\\",
        "int",
        "void",
        "const",
        "struct",
        "name",
        "f",
        "__attribute__",
        "5",
        " ",
        "é",
    ]);
    // Mostly a declaration's beginning, as random first tokens are refused at once.
    let start = prop::sample::select(vec!["", "int a", "int a = ", "int a[", "int f(", "int (*"]);
    (start, prop::collection::vec(tokens, 0..40))
        .prop_map(|(start, tokens)| format!("{start}{}", tokens.join(" ")))
}

proptest! {
    #[test]
    fn test_parse_declaration_answers_any_tokens(signature in declaration_like()) {
        // When
        let result = parse_declaration(&signature);

        // Then — a declaration, or an error a caller can point at
        if let Err(error) = result {
            prop_assert!(signature.is_char_boundary(error.offset), "{error}");
        }
    }

    #[test]
    fn test_parse_declaration_answers_any_text(signature in "\\PC{0,60}") {
        // When
        let result = parse_declaration(&signature);

        // Then
        if let Err(error) = result {
            prop_assert!(signature.is_char_boundary(error.offset), "{error}");
        }
    }

    #[test]
    fn test_parse_declaration_names_what_any_literal_initialises(text in "[^'\\\\]{0,20}") {
        // Given
        let signature = format!("char c = '{text}'");

        // When / Then
        prop_assert_eq!(declared_name(&signature), Ok("c".to_string()));
    }
}
