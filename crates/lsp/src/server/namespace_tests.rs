//! Names of two namespaces in one project: what each request answers for a
//! reference from one into the other, and what a rename leaves alone.

use lsp_types::{GotoDefinitionResponse, Position};

use super::bazel_manifest_tests::{bazel_workspace, completed_labels, granted, library, manifest};
use super::test_support::*;

/// The page of the namespace `ours`, whose references the tests ask about.
const OURS: &str = "\
Ours
====

.. _both:

Our part
--------

:ref:`both`
:ref:`ext:both`
:ref:`only-ext`
:ref:`ext:only-ext`
:external:ref:`only-ext`
:ref:`ext:nothing`

.. _spare:

Spare
-----
";

/// The page of the namespace `ext`.
const THEIRS: &str = "\
Theirs
======

.. _both:

Their part
----------

.. _only-ext:

Only there
----------

:ref:`both`
:ref:`only-ext`

.. _there:

There
-----
";

/// A page of `ours` that links into `ext` in Markdown.
const NOTES: &str = "# Notes\n\n[x](inv:ext#there) [](#ext:only-ext)\n";

/// A server over the two pages, with both open, in a site that lists `unprefixed`
/// types and has an inventory called `inventory`.
fn server(name: &str, unprefixed: &str, inventory: &str) -> (Workspace, ServerState) {
    let of = |namespace: &str| serde_json::json!({ "namespace": namespace });
    let allowed = serde_json::json!({
        "namespace": "ours", "allowed_docs": ["index.rst", "ext.rst", "notes.md"],
    });
    let index = library("//:docs", &["index.rst", "notes.md"], &allowed);
    let ext = library("//ext:docs", &["ext.rst"], &of("ext"));
    let mut site: serde_json::Value =
        serde_json::from_str(&manifest("//:site", vec![index, ext])).unwrap();
    site["inventories"] = serde_json::json!([{
        "name": inventory,
        "base_url": "https://docs.python.org/3/",
        "file": {"source": "python.inv"},
    }]);
    let ours = format!("{OURS}\n.. toctree::\n\n   ext\n   notes\n");
    let files = [
        ("index.rst", ours.as_str()),
        ("ext.rst", THEIRS),
        ("notes.md", NOTES),
        ("site.lsp_manifest.json", &site.to_string()),
    ];
    let workspace = bazel_workspace(name, &files);
    workspace.write("rinx.toml", &format!("unprefixed_types = {unprefixed}\n"));
    write_python_inventory(&workspace.root.join("python.inv"), &[]);
    let mut state = granted(&workspace);
    handle_notification(&mut state, workspace.open("index.rst", &ours));
    handle_notification(&mut state, workspace.open("ext.rst", THEIRS));
    (workspace, state)
}

/// Where the reference on `line` of `index.rst` leads: the file, and the line.
fn leads_to(workspace: &Workspace, state: &mut ServerState, line: u32) -> Option<(String, u32)> {
    let place = Position::new(line, 8);
    match state.definition(&workspace.uri("index.rst"), place)? {
        GotoDefinitionResponse::Scalar(found) => {
            let uri = found.uri.as_str();
            let file = uri.rsplit('/').next().unwrap().to_string();
            Some((file, found.range.start.line))
        }
        other => panic!("not one place: {other:?}"),
    }
}

#[test]
fn test_a_reference_leads_into_another_namespace_by_its_prefix() {
    // Given
    let (workspace, mut state) = server("namespace_prefix", "[]", "python");

    // When
    let rendered = render_all(&mut state);

    // Then — what has no prefix, and what nothing defines
    let codes = workspace.codes_for(&rendered, "index.rst");
    assert_eq!(codes.unwrap(), ["link.broken-ref", "link.broken-ref"]);
    assert_eq!(workspace.codes_for(&rendered, "ext.rst"), None);
    for (line, expected) in [
        (8, Some(("index.rst", 3))),
        (9, Some(("ext.rst", 3))),
        (10, None),
        (11, Some(("ext.rst", 8))),
        (12, Some(("ext.rst", 8))),
        (13, None),
    ] {
        let found = leads_to(&workspace, &mut state, line);
        let found = found.as_ref().map(|(file, line)| (file.as_str(), *line));
        assert_eq!(found, expected, "line {line}");
    }
    let hover = hover_markdown(&mut state, workspace.uri("index.rst"), 9, 8).unwrap();
    assert!(hover.contains("Their part"), "{hover}");
}

#[test]
fn test_a_listed_label_of_two_namespaces_is_contested_as_in_the_build() {
    // Given
    let (workspace, mut state) = server("namespace_listed", "['std:label']", "python");

    // When
    let rendered = render_all(&mut state);

    // Then — `both` is reported at its use, and for both of its documents
    let codes = workspace.codes_for(&rendered, "index.rst").unwrap();
    let expected = [
        "link.ambiguous-target",
        "link.broken-ref",
        "target.duplicate-name",
    ];
    assert_eq!(codes, expected);
    let codes = workspace.codes_for(&rendered, "ext.rst").unwrap();
    assert_eq!(codes, ["link.ambiguous-target", "target.duplicate-name"]);
    let found = leads_to(&workspace, &mut state, 10);
    assert_eq!(found, Some(("ext.rst".to_string(), 8)));
}

#[test]
fn test_references_are_those_of_the_namespace_s_own_label() {
    // Given
    let (workspace, mut state) = server("namespace_references", "[]", "python");
    let mut found = |file: &str, line: u32| {
        let found = references_at(&mut state, workspace.uri(file), line, 8, false).unwrap();
        let places = found.iter().map(|at| {
            let file = at.uri.as_str().rsplit('/').next().unwrap();
            format!("{file}:{}", at.range.start.line)
        });
        let mut places: Vec<_> = places.collect();
        places.sort();
        places
    };

    // When / Then
    assert_eq!(found("index.rst", 8), ["index.rst:8"]);
    assert_eq!(found("ext.rst", 13), ["ext.rst:13", "index.rst:9"]);
}

#[test]
fn test_a_rename_refuses_a_use_with_a_prefix_and_checks_its_own_namespace() {
    // Given
    let (workspace, mut state) = server("namespace_rename", "[]", "python");

    // When — `both` is used as `ext:both` in the other namespace
    let theirs = rename_at(&mut state, workspace.uri("ext.rst"), 13, 7, "new");
    let taken = rename_at(&mut state, workspace.uri("index.rst"), 8, 7, "both-2");
    let free = rename_at(&mut state, workspace.uri("index.rst"), 8, 7, "only-ext-2");

    // Then
    let refusal = theirs.unwrap_err();
    assert!(
        refusal.contains("prefix of its namespace on line 10"),
        "{refusal}"
    );
    assert!(taken.is_ok(), "{taken:?}");
    assert!(free.is_ok(), "{free:?}");

    // When — a name that only the other namespace has is free, one of its own is not
    let theirs_only = rename_at(&mut state, workspace.uri("index.rst"), 8, 7, "only-ext");
    let own = rename_at(&mut state, workspace.uri("index.rst"), 8, 7, "spare");

    // Then — but the reference to `only-ext` that leads nowhere would lead to it
    let refusal = theirs_only.unwrap_err();
    assert!(refusal.contains("leads nowhere now"), "{refusal}");
    assert!(own.unwrap_err().contains("already defined"));
}

#[test]
fn test_a_rename_of_one_of_two_listed_labels_names_the_link_that_would_find_the_other() {
    // Given — `both` leads nowhere, as each namespace has it
    let (workspace, mut state) = server("namespace_rename_listed", "['std:label']", "python");

    // When — on the label itself
    let edit = rename_at(&mut state, workspace.uri("index.rst"), 3, 5, "new");

    // Then
    let refusal = edit.unwrap_err();
    assert!(
        refusal.starts_with("'both' is defined more than once, so a link to it on line 14 of "),
        "{refusal}"
    );
    assert!(
        refusal.ends_with("ext.rst leads nowhere now and would lead to the label 'both'"),
        "{refusal}"
    );
}

#[test]
fn test_a_rename_rewrites_the_name_in_an_inv_link_into_the_namespace() {
    // Given
    let (workspace, mut state) = server("namespace_rename_inv", "[]", "python");

    // When — on the label `there` itself
    let edit = rename_at(&mut state, workspace.uri("ext.rst"), 16, 5, "new").unwrap();

    // Then
    let changes = serde_json::to_value(edit.unwrap()).unwrap().to_string();
    assert!(changes.contains("notes.md"), "{changes}");
    let start = NOTES.lines().nth(2).unwrap().find("there").unwrap();
    assert!(
        changes.contains(&format!("\"character\":{start}")),
        "{changes}"
    );
}

#[test]
fn test_completion_offers_only_labels_that_resolve_as_they_are_offered() {
    // Given
    let (workspace, mut state) = server("namespace_completion", "[]", "python");
    let text = ":ref:`x`\n";
    handle_notification(&mut state, workspace.change("index.rst", 2, text));

    // When
    let offered = completed_labels(&mut state, &workspace, "index.rst", (0, 6));

    // Then — `both` is gone with the text, and the rest is the other's
    assert!(
        !offered.iter().any(|label| label.contains("only-ext")),
        "{offered:?}"
    );

    // When
    let last = u32::try_from(THEIRS.lines().count()).unwrap();
    handle_notification(
        &mut state,
        workspace.change("ext.rst", 2, &format!("{THEIRS}{text}")),
    );
    let offered = completed_labels(&mut state, &workspace, "ext.rst", (last, 6));

    // Then
    assert!(
        offered.iter().any(|label| label == "only-ext"),
        "{offered:?}"
    );
}

#[test]
fn test_an_inventory_called_as_a_namespace_is_reported() {
    // Given
    let (_, state) = server("namespace_clash", "[]", "ext");

    // When
    let findings: Vec<_> = state
        .projects
        .values()
        .flat_map(|project| project.conf_findings().0)
        .collect();

    // Then
    let messages: Vec<_> = findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0]
            .starts_with("'ext' is the name of an inventory and the namespace of '//ext:docs'"),
        "{messages:?}"
    );
}

/// A Sphinx project has one namespace, without a name, so its labels behave as
/// they do in Sphinx: all are found as written, and a prefix is an inventory.
#[test]
fn test_the_labels_of_a_sphinx_project_need_no_prefix() {
    // Given
    let conf = "extensions = ['sphinx.ext.intersphinx']\n\
                intersphinx_mapping = {'python': ('https://docs.python.org/3/', 'python.inv')}\n";
    let index = "\
Home
====

:ref:`setup`
:ref:`a:colon`
:ref:`python:tut`
:ref:`tut`
:ref:`python:setup`
:ref:`twice`

.. _twice:

One
---

.. toctree::

   other
";
    let other = "\
Other
=====

.. _setup:

Set up
------

.. _a:colon:

Colon
-----

.. _twice:

Two
---
";
    let files = [
        ("conf.py", conf),
        ("index.rst", index),
        ("other.rst", other),
    ];
    let workspace = Workspace::new("namespace_sphinx", &files);
    let label = ("tut", "std:label", "tutorial.html#tut");
    write_python_inventory(&workspace.root.join("python.inv"), &[label]);
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    handle_notification(&mut state, workspace.open("index.rst", index));
    handle_notification(&mut state, workspace.open("other.rst", other));

    // When
    let rendered = render_all(&mut state);

    // Then — only what the inventory has not, and what is there twice
    let codes = workspace.codes_for(&rendered, "index.rst").unwrap();
    let expected = [
        "link.broken-ref",
        "link.ambiguous-target",
        "target.duplicate-name",
    ];
    assert_eq!(codes, expected);
    let other_page = |line| Some(("other.rst".to_string(), line));
    assert_eq!(leads_to(&workspace, &mut state, 3), other_page(3));
    assert_eq!(leads_to(&workspace, &mut state, 4), other_page(8));
    let offered = completed_labels(&mut state, &workspace, "index.rst", (3, 6));
    for label in ["setup", "a:colon"] {
        assert!(offered.iter().any(|name| name == label), "{offered:?}");
    }
    let renamed = rename_at(&mut state, workspace.uri("index.rst"), 3, 7, "start").unwrap();
    let changes = serde_json::to_value(renamed.unwrap()).unwrap().to_string();
    assert!(changes.contains("index.rst") && changes.contains("other.rst"));
    let twice = rename_at(&mut state, workspace.uri("index.rst"), 8, 7, "once");
    assert_eq!(twice, Ok(None));
}

/// What the page of each namespace defines besides labels.
const FAMILIES: &str = "\
Names
=====

.. glossary::

   word
      A term.

.. py:module:: pkg

.. py:function:: run()

.. program:: tool

.. option:: --all

.. math:: a
   :label: euler

";

/// A server over two pages with [`FAMILIES`], of which that of `ours` goes on with
/// `references`, in a site that lists `unprefixed` types.
fn server_of_families(
    name: &str,
    unprefixed: &str,
    references: &str,
) -> (Workspace, ServerState, u32) {
    let (workspace, mut state) = server(name, unprefixed, "python");
    let ours = format!("{FAMILIES}{references}");
    handle_notification(&mut state, workspace.change("index.rst", 2, &ours));
    handle_notification(&mut state, workspace.change("ext.rst", 2, FAMILIES));
    let first = u32::try_from(FAMILIES.lines().count()).unwrap();
    (workspace, state, first)
}

/// One reference to each of them.
const TO_EACH: [(&str, &str); 5] = [
    ("term", "word"),
    ("py:mod", "pkg"),
    ("py:func", "pkg.run"),
    ("option", "tool --all"),
    ("eq", "euler"),
];

#[test]
fn test_each_family_is_found_in_the_own_namespace_or_by_a_prefix() {
    // Given
    let own = TO_EACH.map(|(role, target)| format!(":{role}:`{target}`\n"));
    let theirs = TO_EACH.map(|(role, target)| format!(":{role}:`ext:{target}`\n"));
    let references = own.concat() + &theirs.concat();
    let (workspace, mut state, first) = server_of_families("families", "[]", &references);

    // When
    let rendered = render_all(&mut state);

    // Then
    assert_eq!(workspace.codes_for(&rendered, "index.rst"), None);
    for (at, file) in ["index.rst", "ext.rst"].into_iter().enumerate() {
        for (offset, (_, target)) in TO_EACH.iter().enumerate() {
            let line = first + u32::try_from(at * TO_EACH.len() + offset).unwrap();
            let found = leads_to(&workspace, &mut state, line).expect(target);
            assert_eq!(found.0, file, "{target}");
            let uri = workspace.uri("index.rst");
            assert!(
                hover_markdown(&mut state, uri, line, 8).is_some(),
                "{target}"
            );
        }
    }
}

#[test]
fn test_each_family_of_two_namespaces_is_contested_if_it_is_listed() {
    // Given
    let references = TO_EACH.map(|(role, target)| format!(":{role}:`{target}`\n"));
    let references = references.concat();
    let (workspace, mut state, _) =
        server_of_families("families_listed", "['std', 'py']", &references);

    // When
    let rendered = render_all(&mut state);

    // Then — the equation alone has no type to list
    let mut codes = workspace.codes_for(&rendered, "index.rst").unwrap();
    codes.sort_unstable();
    let ambiguous = "link.ambiguous-target";
    let described = "object.duplicate-description";
    assert_eq!(
        codes,
        [
            "glossary.duplicate-term",
            ambiguous,
            ambiguous,
            ambiguous,
            ambiguous,
            described,
            described,
            described,
        ]
    );
}

#[test]
fn test_a_rename_of_an_equation_refuses_a_use_with_a_prefix() {
    // Given
    let (workspace, mut state, first) =
        server_of_families("families_rename", "[]", ":eq:`euler`\n:eq:`ext:euler`\n");
    let equation = u32::try_from(
        FAMILIES
            .lines()
            .position(|it| it.contains(":label:"))
            .unwrap(),
    );
    let equation = equation.unwrap();

    // When
    let ours = rename_at(&mut state, workspace.uri("index.rst"), first, 6, "gauss");
    let theirs = rename_at(&mut state, workspace.uri("ext.rst"), equation, 13, "gauss");

    // Then
    let changes = serde_json::to_value(ours.unwrap().unwrap())
        .unwrap()
        .to_string();
    assert!(!changes.contains("ext.rst"), "{changes}");
    let refusal = theirs.unwrap_err();
    assert!(
        refusal.contains("prefix of its namespace on line"),
        "{refusal}"
    );
}

#[test]
fn test_completion_offers_no_name_that_needs_a_prefix() {
    for (role, target) in TO_EACH {
        // Given — only `ext` has the names
        let (workspace, mut state) = server("families_completion", "[]", "python");
        handle_notification(&mut state, workspace.change("ext.rst", 2, FAMILIES));
        let text = format!(":{role}:`x`\n");
        handle_notification(&mut state, workspace.change("index.rst", 2, &text));

        // When
        let at = u32::try_from(role.len() + 3).unwrap();
        let offered = completed_labels(&mut state, &workspace, "index.rst", (0, at));

        // Then
        let last = target.rsplit([' ', '.']).next().unwrap();
        assert!(
            !offered.iter().any(|label| label.contains(last)),
            "{role}: {offered:?}"
        );
    }
}
