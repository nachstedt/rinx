//! Completing in and beside an inline literal of reStructuredText, which may
//! start on a line above the cursor and end on one below.

use super::completion_tests::{completion, list, server_with_notes};
use super::test_support::*;

/// The labels offered at the `¦` of `marked` in the notes.
fn labels_at_cursor(name: &str, marked: &str) -> Vec<String> {
    let (before, _) = marked.split_once('¦').expect("a cursor");
    let (above, line) = before.rsplit_once('\n').unwrap_or(("", before));
    let number = if before.contains('\n') {
        above.matches('\n').count() + 1
    } else {
        0
    };
    let (workspace, mut state) = server_with_notes(name, &marked.replacen('¦', "", 1));
    let request = completion(
        workspace.uri("guide/notes.rst"),
        u32::try_from(number).expect("a line"),
        u32::try_from(line.chars().count()).expect("a character"),
    );
    let items = list(&handle_request(&mut state, request)).map(|list| list.items);
    let items = items.unwrap_or_default().into_iter();
    items.map(|item| item.label).collect()
}

#[test]
fn test_completion_offers_nothing_in_a_literal_wherever_it_starts_and_ends() {
    // Given
    let cases = [
        "``a\n:re¦\nb`` c",
        "``a\n:re¦ b`` c",
        "``a\n:re¦:`x`\nb`` c",
        "``a\n:ref:`in¦\nb`` c",
        "``a\n:ref:`in¦`\nb`` c",
        "``a\n:ref:`in¦`` c",
        "``a\n:ref:`in¦b`` c `d`",
        "``a\n:ref:`T <in¦>`\nb`` c",
        "``a\n:py:func:`in¦\nb`` c",
        "- ``a\n  :re¦\n  b`` c",
        ".. default-role:: ref\n\n``a\n`in¦\nb`` c",
    ];

    for marked in cases {
        // When / Then
        let labels = labels_at_cursor("completion_in_literals", marked);
        assert_eq!(labels, Vec::<String>::new(), "{marked:?}");
    }
}

#[test]
fn test_completion_offers_what_stands_beside_a_literal() {
    // Given
    let cases = [
        ("``a\n:re¦\n\nb`` c", "ref"),
        ("``a\n:re¦\nb", "ref"),
        ("``a``\n:re¦\n``b``", "ref"),
        ("``a\n:ref:`in¦\nb", "install"),
        ("- ``a\n- :re¦\n- b``", "ref"),
        (":ref:`in¦` ``a\nb``", "install"),
        (".. unknown::\n\n   :ref:`in¦", "install"),
        (".. unknown::\n\n   :re¦", "ref"),
    ];

    for (marked, label) in cases {
        // When / Then
        let labels = labels_at_cursor("completion_beside_literals", marked);
        assert!(labels.iter().any(|it| it == label), "{marked:?}");
    }
}
