//! Renaming what several namespaces have by one name: every use of it changes,
//! with its prefix or without, and none of the others.

use std::collections::BTreeMap;

use rinx_ast::SourceFormat;

use super::bazel_manifest_tests::{bazel_workspace, granted, library, manifest};
use super::rename_tests::applied;
use super::test_support::*;

/// What the name `old` of `ext` is marked with in the texts of a test, and that of
/// `ours`.
const MARKS: [char; 2] = ['@', '%'];

/// The text that `marked` stands for.
fn unmarked(marked: &str) -> String {
    marked.replace(MARKS, "")
}

/// `marked` with the names between two of `mark` changed to `new`.
fn with_new_names(marked: &str, mark: char, new: &str) -> String {
    unmarked(&marked.replace(&format!("{mark}old{mark}"), new))
}

/// A server over `files`, of which `ext.rst` and `more.md` are of the namespace
/// `ext` and the others of `ours`, in a site that lists `unprefixed` types.
fn server_over(
    name: &str,
    unprefixed: &str,
    files: &[(&'static str, &str)],
) -> (Workspace, ServerState) {
    let is_document = |name: &&&str| SourceFormat::of_path(name).is_some();
    let names: Vec<_> = files.iter().map(|(name, _)| *name).collect();
    let (theirs, others): (Vec<&str>, Vec<&str>) = names
        .iter()
        .partition(|name| ["ext.rst", "more.md"].contains(name));
    let (ours, data): (Vec<&str>, Vec<&str>) = others.iter().partition(|name| is_document(name));
    let documents: Vec<_> = names.iter().filter(is_document).collect();
    let ours = library(
        "//:docs",
        &ours,
        &serde_json::json!({ "namespace": "ours", "parse_data": data, "allowed_docs": documents }),
    );
    let theirs = library(
        "//ext:docs",
        &theirs,
        &serde_json::json!({ "namespace": "ext" }),
    );
    let workspace = bazel_workspace(name, &[]);
    for (name, marked) in files {
        workspace.write(name, &unmarked(marked));
    }
    let site = manifest("//:site", vec![ours, theirs]);
    workspace.write("site.lsp_manifest.json", &site);
    workspace.write("rinx.toml", &format!("unprefixed_types = {unprefixed}\n"));
    let mut state = granted(&workspace);
    for (name, marked) in files {
        if SourceFormat::of_path(name).is_some() {
            handle_notification(&mut state, workspace.open(name, &unmarked(marked)));
        }
    }
    (workspace, state)
}

/// The place of each `mark` that opens a name in `marked`: where the name starts
/// without any marks.
fn places(marked: &str, mark: char) -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    let name = format!("{mark}old{mark}");
    for (number, line) in marked.lines().enumerate() {
        let opened = line.match_indices(&name);
        found.extend(opened.map(|(at, _)| {
            let character = unmarked(&line[..at]).chars().count();
            (
                u32::try_from(number).unwrap(),
                u32::try_from(character).unwrap(),
            )
        }));
    }
    found
}

/// Renames what `files` mark with `mark` from each place that is marked so in a
/// document, and checks that all of these change and nothing else does.
fn check_from_everywhere(
    (workspace, state): (&Workspace, &mut ServerState),
    files: &[(&'static str, &str)],
    mark: char,
) {
    let with_it = files
        .iter()
        .filter(|(_, text)| !places(text, mark).is_empty());
    let expected: BTreeMap<_, _> = with_it
        .map(|(name, text)| (name.to_string(), with_new_names(text, mark, "new")))
        .collect();
    assert!(!expected.is_empty());
    for (name, marked) in files {
        if SourceFormat::of_path(name).is_none() {
            continue;
        }
        let text = unmarked(marked);
        let lines: Vec<_> = text.lines().collect();
        for (line, character) in places(marked, mark) {
            // Nothing is asked at a named reference yet (#388), nor at the
            // definition of a link, but both change.
            let line_text = lines[line as usize];
            let behind = &line_text[character as usize + "old".len()..];
            if line_text.contains("]: ") || behind.starts_with('_') {
                continue;
            }
            let edit = rename_at(state, workspace.uri(name), line, character, "new");
            let edit = edit
                .unwrap_or_else(|refusal| panic!("{name}:{line}:{character}: {refusal}"))
                .unwrap_or_else(|| panic!("{name}:{line}:{character}: names nothing"));
            let changed = applied(workspace, edit);
            assert_eq!(changed, expected, "{name}:{line}:{character}");
        }
    }
}

#[test]
fn test_a_label_is_renamed_from_everywhere_in_its_namespace_alone() {
    // Given — `old` of each namespace, used in every way
    let index = "\
Ours
====

.. _%old%:

Our part
--------

:ref:`%old%` :ref:`ours:%old%` :ref:`x <%old%>` :any:`%old%` %old%_

:ref:`ext:@old@` :ref:`x <ext:@old@>` :any:`ext:@old@`

:external:ref:`@old@` :external:ref:`ext:@old@` :external+ext:ref:`@old@`

:external+ours:ref:`%old%` :term:`old`

.. csv-table::

   1, \":ref:`ext:@old@` \"\"q\"\"\", :ref:`%old%`

.. |s| replace:: :ref:`ext:@old@`

See |s|.

.. include:: part.txt

.. toctree::

   ext
   more
   notes
";
    let notes = "\
# Notes

{ref}`ext:@old@` {ref}`%old%` {any}`ext:@old@` {external+ext:ref}`@old@`

[](#ext:@old@) [x](ext:@old@) [x](<#ext:@old@>) [](#%old%) [](#ours:%old%)

[](inv:ext#@old@) [](inv:ext:std:label#@old@) [](ext.rst#@old@) [](index.rst#%old%)

[a] and [b][]

[a]: #ext:@old@
[b]: <inv:ext#@old@>
";
    let theirs = "\
Theirs
======

.. _@old@:

Their part
----------

:ref:`@old@` :ref:`ext:@old@` :ref:`ours:%old%` @old@_
";
    let more = "# More\n\n[](#@old@) [](#ours:%old%) {ref}`ext:@old@`\n";
    let part = "A :ref:`ext:@old@` and :ref:`%old%`.\n";
    let files = [
        ("index.rst", index),
        ("notes.md", notes),
        ("ext.rst", theirs),
        ("more.md", more),
        ("part.txt", part),
    ];
    let (workspace, mut state) = server_over("namespace_rename_labels", "[]", &files);

    // When / Then
    for mark in MARKS {
        check_from_everywhere((&workspace, &mut state), &files, mark);
    }
}

#[test]
fn test_a_listed_label_is_renamed_where_it_is_used_with_and_without_its_prefix() {
    // Given
    let index =
        "Ours\n====\n\n:ref:`@old@` :ref:`ext:@old@` :any:`@old@`\n\n.. toctree::\n\n   more\n";
    let more = "# More\n\n(@old@)=\n## Part\n\n[](#@old@)\n";
    let notes = "# Notes\n\n[](#@old@) [](#ext:@old@) [](more.md#@old@) [](more.md#part)\n";
    let files = [("index.rst", index), ("more.md", more), ("notes.md", notes)];
    let (workspace, mut state) = server_over("namespace_rename_listed", "['std:label']", &files);

    // When / Then
    check_from_everywhere((&workspace, &mut state), &files, '@');
}

#[test]
fn test_an_equation_is_renamed_where_another_namespace_uses_it() {
    for (name, option) in [
        ("namespace_rename_equation", "label"),
        ("namespace_rename_equation_name", "name"),
    ] {
        // Given
        let equation = |mark: char| format!(".. math:: a\n   :{option}: {mark}old{mark}\n\n");
        let index = format!(
            "Ours\n====\n\n{}:eq:`%old%` :eq:`ext:@old@` :any:`ext:@old@`\n",
            equation('%')
        );
        let theirs = format!("Theirs\n======\n\n{}:eq:`@old@`\n", equation('@'));
        let notes = "# Notes\n\n{eq}`ext:@old@` [](#ext:@old@) [](#%old%)\n";
        let files = [
            ("index.rst", index.as_str()),
            ("ext.rst", &theirs),
            ("notes.md", notes),
        ];
        let (workspace, mut state) = server_over(name, "[]", &files);

        // When / Then
        for mark in MARKS {
            check_from_everywhere((&workspace, &mut state), &files, mark);
        }
    }
}

#[test]
fn test_an_alias_used_with_a_prefix_stays() {
    // Given
    let theirs = "Theirs\n======\n\n.. _docs: old_\n\n.. _old:\n\nPart\n----\n";
    let index = "Ours\n====\n\n:ref:`ext:docs` :ref:`ext:old`\n";
    let files = [("index.rst", index), ("ext.rst", theirs)];
    let (workspace, mut state) = server_over("namespace_rename_alias", "[]", &files);

    // When
    let edit = rename_at(&mut state, workspace.uri("index.rst"), 3, 26, "new");
    let through = rename_at(&mut state, workspace.uri("index.rst"), 3, 8, "new");

    // Then
    let changed = applied(&workspace, edit.unwrap().unwrap());
    assert_eq!(changed["index.rst"], index.replace("ext:old", "ext:new"));
    assert_eq!(
        changed["ext.rst"],
        theirs.replace("old_", "new_").replace("_old:", "_new:")
    );
    assert!(through.unwrap_err().contains("through an alias"));
}

#[test]
fn test_prepare_rename_shows_the_name_without_its_prefix() {
    // Given
    let theirs = "Theirs\n======\n\n.. _old:\n\nPart\n----\n";
    let index = "Ours\n====\n\n:ref:`ext:old`\n";
    let files = [("index.rst", index), ("ext.rst", theirs)];
    let (workspace, mut state) = server_over("namespace_rename_prepare", "[]", &files);

    // When
    let at = lsp_types::Position::new(3, 7);
    let prepared = state.prepare_rename(&workspace.uri("index.rst"), at);

    // Then
    let Ok(Some(lsp_types::PrepareRenameResponse::RangeWithPlaceholder { range, placeholder })) =
        prepared
    else {
        panic!("{prepared:?}");
    };
    assert_eq!((range.start.character, range.end.character), (10, 13));
    assert_eq!(placeholder, "old");
}

#[test]
fn test_a_new_name_is_refused_that_would_lead_a_link_elsewhere() {
    let section = |label: &str| format!(".. _{label}:\n\nPart\n----\n\n");
    let theirs = format!("Theirs\n======\n\n{}", section("old"));
    let glossary = "Theirs\n======\n\n.. glossary::\n\n   word\n      A term.\n";
    for (name, unprefixed, ours, theirs, (file, line), new, reason) in [
        // Another namespace has the name, and labels need no prefix.
        (
            "namespace_refused_contested",
            "['std:label']",
            format!("{}{}", section("free"), section("taken")),
            theirs.as_str(),
            ("ext.rst", 3),
            "taken",
            "already defined",
        ),
        // `ext:new` is a label of `ours`, which is found first.
        (
            "namespace_refused_captured",
            "[]",
            format!("{}:ref:`ext:old`\n", section(r"ext\:new")),
            &theirs,
            ("ext.rst", 3),
            "new",
            "would no longer lead there",
        ),
        // `:any:` finds the own label before the term of another namespace.
        (
            "namespace_refused_own_first",
            "['std:term']",
            format!("{}:any:`word`\n", section("old")),
            glossary,
            ("index.rst", 3),
            "word",
            "would no longer lead there",
        ),
    ] {
        // Given
        let index = format!("Ours\n====\n\n{ours}");
        let files = [("index.rst", index.as_str()), ("ext.rst", theirs)];
        let (workspace, mut state) = server_over(name, unprefixed, &files);

        // When
        let refused = rename_at(&mut state, workspace.uri(file), line, 5, new);

        // Then
        let refusal = refused.unwrap_err();
        assert!(refusal.contains(reason), "{name}: {refusal}");
    }
}

#[test]
fn test_a_name_of_another_namespace_is_free_where_it_needs_a_prefix() {
    // Given
    let section = |label: &str| format!("Page\n====\n\n.. _{label}:\n\nPart\n----\n");
    let files = [
        ("index.rst", &*section("old")),
        ("ext.rst", &section("taken")),
    ];
    let (workspace, mut state) = server_over("namespace_rename_free", "[]", &files);

    // When
    let edit = rename_at(&mut state, workspace.uri("index.rst"), 3, 5, "taken");

    // Then
    let changed = applied(&workspace, edit.unwrap().unwrap());
    assert_eq!(
        changed,
        BTreeMap::from([("index.rst".to_string(), section("taken"))])
    );
}

#[test]
fn test_a_prefix_written_with_an_encoding_is_not_rewritten() {
    // Given
    let theirs = "Theirs\n======\n\n.. _old:\n\nPart\n----\n";
    let files = [("ext.rst", theirs), ("notes.md", "# Notes\n")];
    let (workspace, mut state) = server_over("namespace_rename_encoded", "[]", &files);
    let encoded = "# Notes\n\n[](#%65xt:old)\n";
    handle_notification(&mut state, workspace.change("notes.md", 2, encoded));

    // When
    let refused = rename_at(&mut state, workspace.uri("ext.rst"), 3, 5, "new");

    // Then
    let refusal = refused.unwrap_err();
    assert!(refusal.contains("written with an escape"), "{refusal}");
}

#[test]
fn test_a_label_in_a_file_outside_the_workspace_is_not_renamed_from_its_uses() {
    // Given — a module of another repository lies outside of every folder
    let theirs = "Theirs\n======\n\n.. _old:\n\nPart\n----\n";
    let index = "Ours\n====\n\n:ref:`ext:old`\n";
    let files = [("index.rst", index), ("ext.rst", theirs)];
    let (workspace, mut state) = server_over("namespace_rename_outside", "[]", &files);
    state.folders = vec![workspace.root.join("index.rst")];

    // When
    let refused = rename_at(&mut state, workspace.uri("index.rst"), 3, 11, "new");

    // Then
    let refusal = refused.unwrap_err();
    assert!(
        refusal.ends_with("ext.rst is outside every workspace folder"),
        "{refusal}"
    );
}
