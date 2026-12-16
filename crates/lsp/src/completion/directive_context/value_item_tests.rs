//! Finding the item of an option's value the cursor is on.

use super::*;

#[test]
fn test_list_item_at_finds_the_item_under_the_cursor() {
    // Given
    let context = ValueContext {
        directive: WrittenDirective {
            name: "req".to_string(),
            argument: String::new(),
            in_substitution: false,
        },
        option: "tags".to_string(),
        value: "ui,  co , docs".to_string(),
        value_start: 0,
        cursor: 6,
        id: None,
    };

    // When
    let (range, listed) = list_item_at(&context);

    // Then
    assert_eq!(range, 5..7);
    assert_eq!(listed, ["ui", "docs"]);
}

#[test]
fn test_value_item_at_is_the_whole_value_unless_a_list() {
    // Given
    let context = ValueContext {
        directive: WrittenDirective {
            name: "req".to_string(),
            argument: String::new(),
            in_substitution: false,
        },
        option: "supersedes".to_string(),
        value: "R_1, R".to_string(),
        value_start: 3,
        cursor: 6,
        id: None,
    };

    // When
    let (whole, beside) = value_item_at(&context, false);
    let (item, listed) = value_item_at(&context, true);

    // Then
    assert_eq!(whole, 3..9);
    assert!(beside.is_empty());
    assert_eq!(item, 8..9);
    assert_eq!(listed, ["R_1"]);
}

proptest::proptest! {
    #[test]
    fn test_list_item_at_stays_within_the_value(
        value in "[ a-z,é]{0,16}",
        cursor in 0usize..20,
    ) {
        // Given
        let context = ValueContext {
            directive: WrittenDirective {
                name: "req".to_string(),
                argument: String::new(),
                in_substitution: false,
            },
            option: "tags".to_string(),
            value: value.clone(),
            value_start: 4,
            cursor,
            id: None,
        };

        // When
        let (range, _) = list_item_at(&context);

        // Then
        proptest::prop_assert!(range.start <= range.end);
        proptest::prop_assert!(range.end <= 4 + value.chars().count());
    }
}
