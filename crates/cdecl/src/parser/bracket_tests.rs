//! Brackets and quotes in the spans kept verbatim (array sizes, bitfield
//! widths, initialisers), balanced or not, and nesting without end. What each
//! declaration names, if anything, is what Sphinx's C domain answers.

use super::*;

/// What `signature` initialises its name with.
fn initializer_of(signature: &str) -> Option<String> {
    parse_declaration(signature)
        .unwrap_or_else(|error| panic!("{signature:?}: {error}"))
        .initializer
}

#[test]
fn test_rejects_a_closing_bracket_nothing_opened() {
    // Given
    let signatures = [
        "int a = x ]",
        "int a = x )",
        "int a = x }",
        "int a = f(x)]",
        "int a : 3 ]",
        "int a[]]",
        "int a[)",
        "int a[}]",
        "int a)",
        "int a }",
        "int f(int a) = x ]",
        "int f(int a = x ])",
        "int f(int a : 3 })",
        "int f(int a])",
        "int f(int a))",
    ];

    // When / Then
    for signature in signatures {
        assert!(parse_declaration(signature).is_err(), "{signature:?}");
    }
}

#[test]
fn test_reports_a_stray_closing_bracket_where_it_stands() {
    // Given
    let signature = "int a = x ]";

    // When
    let error = parse_declaration(signature).unwrap_err();

    // Then
    assert_eq!(error.offset, 10);
    assert_eq!(error.message, "unexpected ']' after declaration");
}

#[test]
fn test_names_a_declaration_whose_initialiser_leaves_a_bracket_open() {
    // Given — nothing after the initialiser could be misread, so the name
    // stands, as in Sphinx.
    let signatures = ["int a = (x", "int a = (x]", "int a = (x])", "int a = [x)]"];

    // When / Then
    for signature in signatures {
        assert_eq!(
            declared_name(signature).as_deref(),
            Ok("a"),
            "{signature:?}"
        );
    }
}

#[test]
fn test_rejects_a_span_whose_open_bracket_swallows_the_rest() {
    // Given
    let signatures = ["int a[(]", "int a[1", "int f(int a = (x)", "int f(int a"];

    // When / Then
    for signature in signatures {
        assert!(parse_declaration(signature).is_err(), "{signature:?}");
    }
}

#[test]
fn test_captures_a_braced_initialiser_whole() {
    // Given
    let signature = "int a[] = {1, {2, 3}}";

    // When / Then
    assert_eq!(initializer_of(signature).as_deref(), Some("{1, {2, 3}}"));
    assert_eq!(declared_name(signature).as_deref(), Ok("a"));
}

#[test]
fn test_captures_a_braced_default_value_of_a_parameter() {
    // Given
    let signature = "int f(struct p a = {1, 2}, int b)";

    // When
    let declaration = parse_declaration(signature).expect("should parse");

    // Then
    let Declarator::Function { parameters, .. } = &declaration.declarator else {
        panic!("expected a function declarator");
    };
    assert_eq!(parameters.len(), 2);
    assert_eq!(parameters[0].initializer.as_deref(), Some("{1, 2}"));
}

#[test]
fn test_reads_brackets_and_commas_in_a_literal_as_its_text() {
    // Given
    let cases = [
        ("char c = ']'", "']'"),
        ("char c = '('", "'('"),
        (r"char c = '\''", r"'\''"),
        (r#"char *c = "a, b)""#, r#""a, b)""#),
        (r#"char *c = "\"]""#, r#""\"]""#),
        (r#"wchar_t *c = L"}""#, r#"L"}""#),
    ];

    // When / Then
    for (signature, expected) in cases {
        assert_eq!(initializer_of(signature).as_deref(), Some(expected));
        assert_eq!(declared_name(signature).as_deref(), Ok("c"));
    }
}

#[test]
fn test_reads_a_literal_default_value_among_parameters() {
    // Given
    let signature = "int split(char *text, char separator = ',', int limit)";

    // When
    let declaration = parse_declaration(signature).expect("should parse");

    // Then
    let Declarator::Function { parameters, .. } = &declaration.declarator else {
        panic!("expected a function declarator");
    };
    assert_eq!(parameters.len(), 3);
    assert_eq!(parameters[1].initializer.as_deref(), Some("','"));
}

#[test]
fn test_rejects_declarators_nested_without_end() {
    // Given — each of these would build a tree one level deeper per
    // repetition, which nothing could walk or drop on a thread's stack.
    let deep = |repeated: &str| repeated.repeat(100_000);
    let signatures = [
        format!("int {}a", deep("*")),
        format!("int {}a", deep("(")),
        format!("int {}a", deep("(*")),
        format!("int a{}", deep("[]")),
        format!("int a{}", deep("()")),
        format!("int a{}", deep("(int")),
        format!("int a{}", deep("[")),
    ];

    // When / Then
    for signature in signatures {
        assert!(parse_declaration(&signature).is_err());
    }
}

#[test]
fn test_counts_the_nesting_inside_a_group_with_the_suffixes_after_it() {
    // Given — two halves that each stay below the bound
    let half = MAX_DECLARATOR_DEPTH / 2 + 1;
    let signature = format!("int (*a{}){}", "[]".repeat(half), "[]".repeat(half));

    // When / Then
    assert!(parse_declaration(&signature).is_err());
}

#[test]
fn test_gives_every_parameter_the_same_nesting_to_use() {
    // Given — more suffixes in total than one declarator may have
    let parameters = vec!["int a[1][2]"; MAX_DECLARATOR_DEPTH];
    let signature = format!("int f({})", parameters.join(", "));

    // When / Then
    assert_eq!(declared_name(&signature).as_deref(), Ok("f"));
}

#[test]
fn test_keeps_an_initialiser_of_any_nesting() {
    // Given — the span is scanned, not descended into
    let brackets = 100_000;
    let signature = format!("int a = {}{}", "(".repeat(brackets), ")".repeat(brackets));

    // When / Then
    assert_eq!(declared_name(&signature).as_deref(), Ok("a"));
}
