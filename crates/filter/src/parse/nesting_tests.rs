//! Filters nested, or going on, without end: this parser runs on every
//! keystroke of the live-preview path, so neither may exhaust the stack.

use std::borrow::Cow;

use super::*;
use crate::eval::FilterSubject;
use crate::value::FieldValue;

/// Far more operands or levels than a thread's stack has room for.
const MANY: usize = 100_000;

/// A subject whose every field is its own name.
struct Names;

impl FilterSubject for Names {
    fn field(&self, name: &FieldName) -> Cow<'_, FieldValue> {
        Cow::Owned(FieldValue::Text(name.as_str().to_string()))
    }
}

/// How many operators stand above the deepest operand of `expr`.
fn levels(expr: &Expr) -> usize {
    match expr {
        Expr::And(left, right) | Expr::Or(left, right) => 1 + levels(left).max(levels(right)),
        Expr::Not(inner) => 1 + levels(inner),
        _ => 0,
    }
}

fn operand(name: &str) -> Expr {
    parse_filter(name).unwrap()
}

#[test]
fn test_deeply_nested_groups_and_negations_are_refused() {
    // Given
    let inputs = [
        format!("{}a{}", "(".repeat(200), ")".repeat(200)),
        "(".repeat(MANY),
        format!("{}a", "not ".repeat(MANY)),
        format!("{}a", "not (".repeat(MANY)),
    ];

    // When / Then
    for input in inputs {
        let failure = parse_filter(&input).expect_err("expected this filter to be refused");
        assert!(matches!(
            failure.kind,
            FilterErrorKind::Unsupported {
                construct: "expressions nested this deeply",
                ..
            }
        ));
    }
}

#[test]
fn test_a_negation_nested_too_deeply_is_reported_where_it_stands() {
    // Given
    let input = format!("{}a", "not ".repeat(MAX_DEPTH + 1));

    // When
    let failure = parse_filter(&input).unwrap_err();

    // Then
    assert_eq!((failure.offset, failure.length), (4 * MAX_DEPTH, 3));
}

#[test]
fn test_any_number_of_operands_is_read_and_answered() {
    // Given — only the last operand decides
    let any = format!("{}yes == \"yes\"", "a == \"b\" or ".repeat(MANY));
    let all = format!("{}yes == \"no\"", "a == \"a\" and ".repeat(MANY));

    // When
    let (any, all) = (parse_filter(&any).unwrap(), parse_filter(&all).unwrap());

    // Then
    assert!(any.matches(&Names));
    assert!(!all.matches(&Names));
    assert_eq!(levels(&any), 17);
    assert_eq!(any.field_names().len(), MANY + 1);
}

#[test]
fn test_join_balanced_keeps_the_operands_in_order() {
    // Given
    let names = ["a", "b", "c", "d", "e"];
    let mut operands = names.map(operand).into_iter();
    let first = operands.next().unwrap();

    // When
    let joined = join_balanced(first, operands.collect(), Expr::Or);

    // Then
    let read: Vec<&str> = joined
        .field_names()
        .into_iter()
        .map(FieldName::as_str)
        .collect();
    assert_eq!(read, names);
    assert_eq!(levels(&joined), 3);
}

#[test]
fn test_join_balanced_leaves_a_single_operand_alone() {
    // When / Then
    assert_eq!(
        join_balanced(operand("a"), Vec::new(), Expr::And),
        operand("a")
    );
}
