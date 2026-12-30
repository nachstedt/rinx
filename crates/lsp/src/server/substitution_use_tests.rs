//! What names a definition in the text of a substitution, and in the
//! `:target:` of an image: where find-references lists it, go to definition
//! follows it and a rename rewrites it, or refuses to.

use super::markdown_rename_tests::{place, renamed};
use super::test_support::*;

/// A page that defines the label `old`.
const LABEL: &str = ".. _old:\n\nOld\n===\n";

#[test]
fn test_rename_rewrites_the_names_in_the_text_of_a_substitution() {
    // Given — two on one line and one over two, a substitution in another, one
    // used several times and one never
    let text = "See :ref:`old`, |s|, |s| and |t|.\n\n\
                .. |s| replace:: :ref:`old` or :ref:`it <old>` and\n   more :ref:`it\n   <old>`\n\
                .. |t| replace:: |s| :any:`old`\n\
                .. |never| replace::\n   :ref:`old`\n";

    // When
    let after = renamed(
        "substitution_rename",
        &[("a.rst", text), ("b.rst", LABEL)],
        "old",
        "new name",
    );

    // Then
    let expected = [text, LABEL].map(|text| text.replace("old", "new name"));
    assert_eq!(after, Ok(expected.to_vec()));
}

#[test]
fn test_rename_starts_in_the_text_of_a_substitution() {
    // Given — one that is used, and one that is not
    for uses in ["|s|\n\n", ""] {
        let text = format!("{uses}.. |s| replace:: x :ref:`old`\n");

        // When
        let files = [("a.rst", text.as_str()), ("b.rst", LABEL)];
        let after = renamed("substitution_rename_from", &files, "old", "new");

        // Then
        let expected = [&text, LABEL].map(|text| text.replace("old", "new"));
        assert_eq!(after, Ok(expected.to_vec()));
    }
}

#[test]
fn test_rename_rewrites_a_named_reference_and_an_entity_s_id_in_a_substitution() {
    // Given
    let text = ".. _old:\n\nT\n=\n\n|s| |a|\n\n.. |s| replace:: old_ and `x <old_>`_\n\
                .. |a| replace:: `it`__\n\n__ old_\n";

    // When
    let after = renamed("substitution_rename_named", &[("a.rst", text)], "old", "b");

    // Then
    assert_eq!(after, Ok(vec![text.replace("old", "b")]));

    // Given — an entity
    let text = "|s|\n\n.. |s| replace:: :need:`R_1`\n";
    let (workspace, mut state) = project_with("substitution_rename_entity", text);
    let index = workspace.uri("index.rst");

    // When
    let edit = rename_at(&mut state, index.clone(), 2, 25, "R_9");

    // Then
    let changes = edit.expect("a rename").expect("an edit").changes;
    let edits = changes.expect("changes").remove(&index).expect("edits");
    assert_eq!(edited(text, edits), text.replace("R_1", "R_9"));
}

#[test]
fn test_rename_rewrites_a_substitution_in_an_included_file_and_in_markdown() {
    // Given
    let text = ".. include:: defs.txt\n\n:ref:`old` |s|\n";
    let fragment = "Shared\n\n.. |s| replace:: :ref:`old`\n";
    let page = "```{eval-rst}\n.. |s| replace::\n   :ref:`old`\n\n|s|\n```\n";
    let files = [
        ("a.rst", text),
        ("b.rst", LABEL),
        ("defs.txt", fragment),
        ("c.md", page),
        ("d.rst", ".. include:: defs.txt\n"),
    ];

    // When
    let after = renamed("substitution_rename_included", &files, "old", "new");

    // Then
    let expected = files.map(|(_, text)| text.replace("old", "new"));
    assert_eq!(after, Ok(expected.to_vec()));
}

#[test]
fn test_rename_rewrites_the_target_of_an_image() {
    // Given
    let text = ".. _old:\n\nOld\n===\n\n.. image:: a.png\n   :target: old_\n\n\
                .. figure:: a.png\n   :target: `old`_\n\n|i| |i|\n\n\
                .. |i| image:: a.png\n   :target:\n      old_\n";
    let page = "(old)=\n# T\n\n```{image} a.png\n:target: old_\n```\n";

    // When
    let after = renamed("image_target_rename", &[("a.rst", text)], "old", "new");
    let phrase = renamed("image_target_phrase", &[("a.rst", text)], "old", "a b");
    let markdown = renamed("image_target_markdown", &[("a.md", page)], "old", "new");

    // Then
    assert_eq!(after, Ok(vec![text.replace("old", "new")]));
    let quoted = text.replace("old_", "`a b`_").replace("old", "a b");
    assert_eq!(phrase, Ok(vec![quoted]));
    assert_eq!(markdown, Ok(vec![page.replace("old", "new")]));
}

#[test]
fn test_rename_refuses_a_name_in_a_substitution_that_no_file_of_it_writes() {
    // Given — in the prolog, used or not
    for uses in ["|s|\n\n", ""] {
        let conf = "rst_prolog = '.. |s| replace:: :ref:`old`'\n";
        let text = format!("{uses}{LABEL}");
        let files = [("conf.py", conf), ("a.rst", text.as_str())];
        let (workspace, mut state) = scanned("substitution_rename_prolog", &files);
        handle_notification(&mut state, workspace.open("a.rst", &text));
        let (line, column) = place(&text, "old");

        // When
        let refused = rename_at(&mut state, workspace.uri("a.rst"), line, column, "new");

        // Then
        let refusal = "'old' is used in the rst_prolog or rst_epilog, which a rename does not edit";
        assert_eq!(refused.map(|_| ()), Err(refusal.to_string()));
    }

    // Given — in the values of Markdown's, of the page or of the project
    let head = "---\nmyst:\n  substitutions:\n    s: '{ref}`old`'\n---\n";
    let label = "(old)=\n# T\n\n{{ s }}\n";
    let of_page = format!("{head}{label}");
    let conf = "extensions = ['myst_parser']\nmyst_enable_extensions = ['substitution']\n";
    let of_project = format!("{conf}myst_substitutions = {{'s': '{{ref}}`old`'}}\n");
    for (conf, text) in [(conf, of_page.as_str()), (&of_project, label)] {
        let files = [("conf.py", conf), ("a.md", text)];
        let (workspace, mut state) = scanned("substitution_rename_values", &files);
        handle_notification(&mut state, workspace.open("a.md", text));
        let (line, column) = place(text, "(old");

        // When
        let refused = rename_at(&mut state, workspace.uri("a.md"), line, column + 1, "new");

        // Then
        let refusal = refused.expect_err("a refusal");
        assert!(refusal.contains("inserts by a substitution"), "{refusal}");
    }
}

#[test]
fn test_references_and_definition_find_what_a_rename_rewrites() {
    // Given
    let text = "|s| |s|\n\n.. |s| replace:: :ref:`old` :doc:`b` :term:`t` :py:func:`f`\n\
                .. |u| replace:: :ref:`old`\n\n.. image:: a.png\n   :target: here_\n\n\
                .. _here:\n\nHere\n====\n\n.. glossary::\n\n   t\n      T.\n\n\
                .. py:function:: f()\n";
    let files = [("conf.py", ""), ("a.rst", text), ("b.rst", LABEL)];
    let (workspace, mut state) = scanned("substitution_references", &files);
    handle_notification(&mut state, workspace.open("a.rst", text));
    let uri = workspace.uri("a.rst");
    let mut found = |line, column| {
        let followed = definition_at(&mut state, uri.clone(), line, column).is_some();
        let uses = references_at(&mut state, uri.clone(), line, column, false);
        let starts = uses.unwrap_or_default().into_iter().map(|location| {
            let start = location.range.start;
            (start.line, start.character)
        });
        (followed, starts.collect::<Vec<_>>())
    };

    // When / Then — each once, however often the substitution is used
    assert_eq!(found(2, 24), (true, vec![(2, 17), (3, 17)]));
    assert_eq!(found(3, 24), (true, vec![(2, 17), (3, 17)]));
    assert_eq!(found(2, 34), (true, vec![(2, 28)]));
    assert_eq!(found(2, 44), (true, vec![(2, 37)]));
    assert_eq!(found(2, 58), (true, vec![(2, 47)]));
    // The label, which only the image names, at its own line
    assert_eq!(found(8, 5), (false, vec![(6, 12)]));
}
