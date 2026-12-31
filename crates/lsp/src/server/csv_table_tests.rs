//! What the server knows of the text in the cells of a `.. csv-table::`: hover,
//! go to definition, find references, diagnostics and rename.

use super::markdown_rename_tests::{place, renamed};
use super::test_support::*;

/// A page whose section has the label `old`, with `body` below it.
fn labelled(body: &str) -> String {
    format!(".. _old:\n\nTitle\n=====\n\n{body}")
}

#[test]
fn test_rename_rewrites_the_uses_in_cells_and_nothing_else() {
    for (name, table) in [
        ("csv_plain", ".. csv-table::\n\n   \":ref:`old`\", 1\n"),
        (
            "csv_many",
            ".. csv-table::\n   :header: é :ref:`old`, b\n\n   äö 日本 old :ref:`x <old>` old_, old_\n",
        ),
        (
            "csv_quoted",
            ".. csv-table::\n\n   \"\"\"q\"\" :ref:`a \"\"b\"\" <old>`\n   :ref:`old`\", 1\n",
        ),
        (
            "csv_dialect",
            ".. csv-table::\n   :delim: ;\n   :escape: ^\n\n   a, b; \"^\"c^\" :ref:`old`\"\n",
        ),
        (
            "csv_nested",
            ".. note::\n\n   - x\n\n     .. csv-table::\n\n        1, :ref:`old`\n",
        ),
        (
            "csv_substitution",
            ".. |s| replace:: x :ref:`old`\n\n.. csv-table::\n\n   |s|, :ref:`old`\n",
        ),
    ] {
        // Given
        let text = labelled(table);
        let markdown = "```{csv-table}\n:header: \"{ref}`old`, é [](#old)\"\n\n\
                        ä, \"\"\"q\"\" {ref}`old`\"\n```\n";

        // When
        let files = [("a.rst", text.as_str()), ("b.md", markdown)];
        let after = renamed(name, &files, "old:", "new");

        // Then — every `old` but the one that is only text
        let expected = |text: &str| text.replace("old", "new").replace("日本 new", "日本 old");
        assert_eq!(
            after,
            Ok(vec![expected(&text), expected(markdown)]),
            "{name}"
        );
    }
}

#[test]
fn test_rename_rewrites_the_uses_in_the_file_of_a_table() {
    // Given a table in a file that is included
    let part = ".. csv-table::\n   :file: data.csv\n   :header: a, :ref:`old`\n";
    let data = "1,\"é \"\"q\"\" :ref:`old`\"\n";
    let text = labelled(".. include:: part.txt\n");
    let files = [
        ("a.rst", text.as_str()),
        ("part.txt", part),
        ("data.csv", data),
    ];

    // When
    let after = renamed("csv_file", &files, "old:", "new");

    // Then
    let expected = files.map(|(_, text)| text.replace("old", "new"));
    assert_eq!(after, Ok(expected.to_vec()));
}

#[test]
fn test_rename_defines_a_label_in_a_cell_anew() {
    // Given
    let text = ".. csv-table::\n\n   \"x\n\n   .. _old:\n\n   Text\", :ref:`t <old>`\n";

    // When
    let after = renamed("csv_label", &[("a.rst", text)], "old>", "new");

    // Then
    assert_eq!(after, Ok(vec![text.replace("old", "new")]));
}

#[test]
fn test_rename_of_an_entity_rewrites_its_uses_in_cells() {
    // Given
    let text = ".. req:: A\n   :id: R_1\n\n.. csv-table::\n\n   \"é \"\"q\"\" :need:`R_1`\", 1\n";
    let files = [
        ("conf.py", CONF),
        ("ubproject.toml", UBPROJECT),
        ("a.rst", text),
    ];
    let (workspace, mut state) = scanned("csv_entity", &files);
    handle_notification(&mut state, workspace.open("a.rst", text));

    // When
    let (line, column) = place(text, "R_1`");
    let edit = rename_at(&mut state, workspace.uri("a.rst"), line, column, "R_2");

    // Then
    let changes = edit.expect("a rename").expect("an edit").changes;
    let edits = changes.expect("changes").remove(&workspace.uri("a.rst"));
    assert_eq!(
        edited(text, edits.expect("edits")),
        text.replace("R_1", "R_2")
    );
}

#[test]
fn test_rename_refuses_a_name_a_cell_does_not_hold_as_it_is() {
    let unread = "would not be read as a name in";
    let moved = "would no longer lead there";
    for (name, table, data, new, reason) in [
        // The quote ends the cell, which breaks off the use.
        ("quote", "", "\":ref:`x <old>`\", 1", "a\"b", unread),
        // The delimiter does.
        ("delimiter", "", ":ref:`old`, 1", "a,b", unread),
        ("colon", ":delim: :", "`old`_: 1", "a:b", unread),
        // Only the page reads the file as CSV.
        (
            "file_quote",
            ":file: d.csv",
            "\":ref:`x <old>`\", 1",
            "a\"b",
            moved,
        ),
        (
            "file_delimiter",
            ":file: d.csv",
            ":ref:`old`, 1",
            "a,b",
            moved,
        ),
    ] {
        // Given
        let in_file = table.contains(":file:");
        let content = if in_file { "" } else { data };
        let text = labelled(&format!(".. csv-table::\n   {table}\n\n   {content}\n"));
        let files = [("a.rst", text.as_str()), ("d.csv", data)];

        // When
        let refused = renamed(&format!("csv_new_{name}"), &files, "old:", new);

        // Then
        let message = refused.expect_err(name);
        assert!(message.contains(reason), "{name}: {message}");
    }
}

#[test]
fn test_rename_refuses_a_name_a_cell_writes_with_an_escape() {
    for (case, label, options, cell) in [
        ("doubled", "a\"b", "", "\":ref:`x <a\"\"b>`\""),
        ("escape", "old", ":escape: ^", "\":ref:`o^ld`\""),
        ("quote", "a|b", ":quote: |", "|:ref:`x <a||b>`|"),
    ] {
        // Given
        let text = format!(
            ".. _{label}:\n\nTitle\n=====\n\n.. csv-table::\n   {options}\n\n   {cell}, 1\n"
        );

        // When
        let at = format!("{label}:");
        let refused = renamed(&format!("csv_{case}"), &[("a.rst", &text)], &at, "new");

        // Then
        let message = refused.expect_err(case);
        let reason = format!("'{label}' is written with an escape in what starts on line 9 of");
        assert!(message.starts_with(&reason), "{case}: {message}");
    }
}

#[test]
fn test_rename_asks_to_save_a_file_of_a_table_that_changed_unseen() {
    // Given
    let text = labelled(".. csv-table::\n   :file: d.csv\n");
    let files = [("a.rst", text.as_str()), ("d.csv", ":ref:`old`, 1\n")];
    let (workspace, mut state) = scanned("csv_stale", &files);
    handle_notification(&mut state, workspace.open("a.rst", &text));
    std::fs::write(workspace.root.join("d.csv"), ":ref:`older`, 1\n").expect("written");

    // When
    let (line, column) = place(&text, "old:");
    let refused = rename_at(&mut state, workspace.uri("a.rst"), line, column, "new");

    // Then
    let message = refused.expect_err("a refusal");
    assert!(message.contains("no longer reads as 'old'"), "{message}");
}

#[test]
fn test_the_problems_in_the_file_of_a_table_are_shown_in_that_file() {
    // Given
    let text = ".. csv-table::\n   :file: d.csv\n";
    let data = "a, :nosuch:`x`\n:ref:`gone`, 2\n";
    let files = [("conf.py", ""), ("a.rst", text), ("d.csv", data)];
    let (workspace, mut state) = scanned("csv_file_problems", &files);

    // When
    let mut messages = handle_notification(&mut state, workspace.open("a.rst", text));
    messages.extend(render_all(&mut state));

    // Then
    let mut codes = workspace.codes_for(&messages, "d.csv").expect("a report");
    codes.sort();
    assert_eq!(codes, ["interpreted.unknown-role", "link.broken-ref"]);
}

#[test]
fn test_a_use_in_a_cell_is_followed_hovered_found_and_checked() {
    // Given
    let text = labelled(".. csv-table::\n\n   \"é \"\"q\"\" :ref:`old`\", :ref:`gone`\n");
    let (workspace, mut state) = scanned("csv_views", &[("conf.py", ""), ("a.rst", &text)]);
    let uri = workspace.uri("a.rst");
    handle_notification(&mut state, workspace.open("a.rst", &text));
    let messages = render_all(&mut state);
    let (line, column) = place(&text, "old`");

    // When
    let definition = definition_at(&mut state, uri.clone(), line, column);
    let hover = hover_markdown(&mut state, uri.clone(), line, column);
    let uses = references_at(&mut state, uri, line, column, false).expect("references");

    // Then
    assert!(definition.is_some());
    assert!(hover.is_some_and(|hover| hover.contains("Title")));
    let start = place(&text, ":ref:`old`");
    let found: Vec<_> = uses
        .iter()
        .map(|found| (found.range.start.line, found.range.start.character))
        .collect();
    assert_eq!(found, [start]);
    let broken = place(&text, ":ref:`gone`");
    let problems: Vec<_> = messages
        .iter()
        .flat_map(|message| published(message).diagnostics)
        .map(|problem| (problem.range.start.line, problem.range.start.character))
        .collect();
    assert_eq!(problems, [broken]);
}
