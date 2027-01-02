//! What a completion offers of the names of several namespaces: each item is
//! written into the page and has to lead where it says.

use lsp_types::{CompletionItem, CompletionTextEdit};

use super::bazel_manifest_tests::{completed_items, completed_list};
use super::code_action_tests::apply;
use super::namespace_tests::{server, server_beside};
use super::test_support::*;

/// One thing of each family, whose names end in `suffix`.
fn names(suffix: &str) -> String {
    format!(
        "\
Names
=====

.. _sec{suffix}:

Section
-------

.. figure:: a.png
   :name: fig{suffix}

   Caption

.. glossary::

   word{suffix}
      A term.

.. py:module:: pkg{suffix}

.. py:function:: run{suffix}()

.. program:: tool{suffix}

.. option:: --all

.. program:: None

.. option:: --global{suffix}

.. math:: a
   :label: eq{suffix}

.. math:: b
   :name: named{suffix}

"
    )
}

/// What is written in front of a target and behind it, and the names that a
/// completion there has to offer of what ends in `{}`.
const PLACES: [(&str, &str, &str, &[&str]); 24] = [
    ("index.rst", ":ref:`", "`", &["sec{}", "fig{}", "named{}"]),
    ("index.rst", ":numref:`", "`", &["fig{}"]),
    ("index.rst", ":term:`", "`", &["word{}"]),
    ("index.rst", ":py:mod:`", "`", &["pkg{}"]),
    ("index.rst", ":py:func:`", "`", &["pkg{}.run{}"]),
    (
        "index.rst",
        ":option:`",
        "`",
        &["tool{} --all", "--global{}"],
    ),
    ("index.rst", ":eq:`", "`", &["eq{}", "named{}"]),
    ("index.rst", ":any:`", "`", &EVERYTHING),
    ("index.rst", ":ref:`Title <", ">`", &["sec{}"]),
    ("notes.md", "{ref}`", "`", &["sec{}", "fig{}", "named{}"]),
    ("notes.md", "{numref}`", "`", &["fig{}"]),
    ("notes.md", "{term}`", "`", &["word{}"]),
    ("notes.md", "{py:mod}`", "`", &["pkg{}"]),
    ("notes.md", "{py:func}`", "`", &["pkg{}.run{}"]),
    (
        "notes.md",
        "{option}`",
        "`",
        &["tool{} --all", "--global{}"],
    ),
    ("notes.md", "{eq}`", "`", &["eq{}", "named{}"]),
    ("notes.md", "{any}`", "`", &EVERYTHING),
    ("notes.md", "[](#", ")", &EVERYTHING),
    ("notes.md", "[](project:#", ")", &["sec{}", "eq{}"]),
    ("notes.md", "[](<#", ">)", &EVERYTHING),
    ("index.rst", ":external:ref:`", "`", &["sec{}"]),
    ("index.rst", ":external+ext:term:`", "`", &["word{}"]),
    ("notes.md", "{external:any}`", "`", &["sec{}", "word{}"]),
    (
        "notes.md",
        "[](inv:",
        ")",
        &["ext#sec{}", "ext#tool{}.--all"],
    ),
];

const EVERYTHING: [&str; 9] = [
    "sec{}",
    "fig{}",
    "word{}",
    "pkg{}",
    "pkg{}.run{}",
    "tool{} --all",
    "--global{}",
    "eq{}",
    "named{}",
];

/// The page of `ours`. A figure has a number only if a toctree has its page.
fn our_page() -> String {
    let toctree = ".. toctree::\n\n   ext\n   notes\n\n";
    format!("{}{}{toctree}", names("-o"), names("-both"))
}

/// A server over a page of `ours` and one of `ext`, which have names of their own
/// and some in common, in a site that lists `unprefixed` types.
fn server_of_names(name: &str, unprefixed: &str) -> (Workspace, ServerState) {
    let (workspace, mut state) = server(name, unprefixed, "python");
    let ours = our_page();
    let theirs = format!("{}{}", names("-e"), names("-both"));
    handle_notification(&mut state, workspace.change("index.rst", 2, &ours));
    handle_notification(&mut state, workspace.change("ext.rst", 2, &theirs));
    handle_notification(&mut state, workspace.open("notes.md", "# Notes\n"));
    (workspace, state)
}

/// What `items` write into `text`, whose last line holds `opened` and `closed`.
fn written(text: &str, item: &CompletionItem) -> String {
    match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => apply(text, std::slice::from_ref(edit)),
        other => panic!("no edit: {other:?}"),
    }
}

/// The page `file` with the line `line` at its end, and the number of that line.
fn page_with(file: &str, line: &str) -> (String, u32) {
    let page = match file {
        "notes.md" => "# Notes\n\n".to_string(),
        _ => our_page(),
    };
    let at = u32::try_from(page.lines().count()).unwrap();
    (format!("{page}{line}\n"), at)
}

/// The items offered in `file` where `typed` stands between `opened` and `closed`,
/// and the text they were asked for in.
fn offered(
    (workspace, state): (&Workspace, &mut ServerState),
    version: &mut i32,
    file: &str,
    (opened, typed, closed): (&str, &str, &str),
) -> (Vec<CompletionItem>, String, u32) {
    let (text, line) = page_with(file, &format!("{opened}{typed}{closed}"));
    *version += 1;
    handle_notification(state, workspace.change(file, *version, &text));
    let character = u32::try_from(opened.len() + typed.len()).unwrap();
    let items = completed_items(state, workspace, file, (line, character));
    (items, text, line)
}

/// The files that the use on `line` of `file` leads to, and what is reported there.
fn outcome(
    workspace: &Workspace,
    state: &mut ServerState,
    file: &str,
    line: u32,
    character: usize,
) -> (Option<String>, Vec<String>) {
    let rendered = render_all(state);
    let codes = workspace.codes_for(&rendered, file).unwrap_or_default();
    let links = codes.iter().filter(|code| code.starts_with("link."));
    let place = lsp_types::Position::new(line, u32::try_from(character).unwrap());
    let found = match state.definition(&workspace.uri(file), place) {
        Some(lsp_types::GotoDefinitionResponse::Scalar(found)) => {
            let uri = found.uri.as_str();
            Some(uri.rsplit('/').next().unwrap().to_string())
        }
        _ => None,
    };
    (found, links.map(ToString::to_string).collect())
}

#[test]
fn test_every_name_offered_leads_into_its_namespace_from_every_place() {
    for (name, unprefixed) in [
        ("namespace_completed_prefixed", "[]"),
        ("namespace_completed_listed", "['std', 'py']"),
        ("namespace_completed_labels", "['std:label']"),
    ] {
        // Given
        let (workspace, mut state) = server_of_names(name, unprefixed);
        let mut version = 2;
        for (file, opened, closed, expected) in PLACES {
            // When
            let asked = (opened, "", closed);
            let (items, text, line) = offered((&workspace, &mut state), &mut version, file, asked);

            // Then — each leads to where it says
            for item in &items {
                let what = format!("{unprefixed} {opened}{}", item.label);
                version += 1;
                let text = written(&text, item);
                handle_notification(&mut state, workspace.change(file, version, &text));
                let (found, codes) = outcome(&workspace, &mut state, file, line, opened.len() + 1);
                assert_eq!(codes, Vec::<String>::new(), "{what}");
                let described = item.label_details.as_ref().unwrap();
                assert_eq!(found, described.description, "{what}");
            }

            // Then — and each name is offered, once for each namespace
            for name in expected {
                for (suffix, file) in [
                    ("-o", "index.rst"),
                    ("-both", "index.rst"),
                    ("-e", "ext.rst"),
                    ("-both", "ext.rst"),
                ] {
                    let full = name.replace("{}", suffix);
                    let is_it = |item: &&CompletionItem| {
                        let written = item.label.rsplit(':').next().unwrap();
                        let described = item.label_details.as_ref().unwrap();
                        (full == written || full.ends_with(&format!(".{written}")))
                            && described.description.as_deref() == Some(file)
                    };
                    let count = items.iter().filter(is_it).count();
                    let leads_out = opened.contains("external") || opened.contains("inv:");
                    let is_reached = !leads_out || file == "ext.rst";
                    let labels: Vec<_> = items.iter().map(|it| &it.label).collect();
                    assert_eq!(
                        count,
                        usize::from(is_reached),
                        "{unprefixed} {opened}{full} of {file}: {labels:?}"
                    );
                }
            }
        }
    }
}

/// The labels of the items for `typed` between `opened` and `closed` in `index.rst`,
/// or in `notes.md` for what Markdown writes.
fn labels_for(
    (workspace, state): (&Workspace, &mut ServerState),
    version: &mut i32,
    asked: (&str, &str, &str),
) -> Vec<String> {
    let is_markdown = asked.0.starts_with(['[', '{']);
    let file = if is_markdown { "notes.md" } else { "index.rst" };
    let (items, ..) = offered((workspace, state), version, file, asked);
    items.into_iter().map(|item| item.label).collect()
}

#[test]
fn test_a_prefix_that_is_typed_narrows_to_its_namespace() {
    // Given
    let (workspace, mut state) = server_of_names("namespace_completed_typed", "[]");
    let mut version = 2;

    for (opened, typed, closed, expected) in [
        (
            ":term:`",
            "ext:wo",
            "`",
            &["ext:word-both", "ext:word-e"][..],
        ),
        // By the last part of a name too, as in the own namespace.
        (":py:func:`", "ext:run-e", "`", &["ext:pkg-e.run-e"]),
        (":py:func:`", "run-e", "`", &["ext:pkg-e.run-e"]),
        (
            ":option:`",
            "ext:--all",
            "`",
            &["ext:tool-both --all", "ext:tool-e --all"],
        ),
        (":any:`", "ext:sec", "`", &["ext:sec-both", "ext:sec-e"]),
        ("{any}`", "ext:eq-e", "`", &["ext:eq-e"]),
        (":py:func:`", "ours:", "`", &[]),
    ] {
        // When
        let asked = (opened, typed, closed);
        let mut labels = labels_for((&workspace, &mut state), &mut version, asked);

        // Then — an editor filters what is not scoped by itself
        labels.retain(|label| !opened.contains("term") || label.starts_with(typed));
        assert_eq!(labels, expected, "{opened}{typed}");
    }
}

/// An item whole: its label, what an editor filters it by if that is not the label,
/// the text it inserts, and where that leads.
type Shown = (String, Option<String>, String, String);

/// What a completion shows for `typed` between `opened` and `closed` at the end of a
/// page with `ours`, where `ext.rst` has `theirs`, and whether it is incomplete.
fn shown(
    (workspace, state): (&Workspace, &mut ServerState),
    (ours, theirs): (&str, &str),
    (opened, typed, closed): (&str, &str, &str),
) -> (Vec<Shown>, bool) {
    let is_markdown = opened.starts_with(['[', '{']);
    let page = format!("Ours\n====\n\n{ours}\n");
    let (file, before) = if is_markdown {
        ("notes.md", "# Notes\n\n")
    } else {
        ("index.rst", page.as_str())
    };
    let theirs = format!("Theirs\n======\n\n{theirs}");
    handle_notification(state, workspace.change("ext.rst", 2, &theirs));
    handle_notification(state, workspace.change("index.rst", 2, &page));
    handle_notification(state, workspace.open("notes.md", "# Notes\n"));
    let text = format!("{before}{opened}{typed}{closed}\n");
    handle_notification(state, workspace.change(file, 3, &text));
    let line = u32::try_from(before.lines().count()).unwrap();
    let character = u32::try_from(opened.len() + typed.len()).unwrap();
    let list = completed_list(state, workspace, file, (line, character));
    let items = list.items.into_iter().map(|item| {
        let Some(CompletionTextEdit::Edit(edit)) = item.text_edit else {
            panic!("no edit");
        };
        let leads_to = item.label_details.unwrap().description.unwrap();
        let title = item.detail.unwrap();
        let place = format!("{title} in {leads_to}");
        (item.label, item.filter_text, edit.new_text, place)
    });
    (items.collect(), list.is_incomplete)
}

/// A label called `name` of a section with the title `title`.
fn section(name: &str, title: &str) -> String {
    format!(".. _{name}:\n\n{title}\n-------------\n\n")
}

/// As [`Shown`], from what differs.
fn item(label: &str, filter: Option<&str>, inserted: &str, place: &str) -> Shown {
    let text = str::to_string;
    (text(label), filter.map(text), text(inserted), text(place))
}

#[test]
fn test_a_list_is_incomplete_where_an_item_can_be_typed_in_two_ways() {
    // Given — a label of `ext`, which has to have its prefix or need not
    let theirs = section("env", "Env");
    let place = "Env in ext.rst";
    let bare = item("env", None, "env", place);
    let prefixed = item("ext:env", Some("env"), "ext:env", place);
    let typed_so = item("ext:env", None, "ext:env", place);
    for (at, (unprefixed, (opened, typed, closed), expected)) in [
        ("['std:label']", (":ref:`", "", "`"), &bare),
        ("['std:label']", (":ref:`", "e", "`"), &bare),
        ("['std:label']", (":ref:`", "ex", "`"), &typed_so),
        ("['std:label']", ("{ref}`", "e", "`"), &bare),
        ("['std:label']", ("[](#", "", ")"), &bare),
        ("['std:label']", ("[](#", "e", ")"), &bare),
        ("['std:label']", ("[](<#", "e", ">)"), &bare),
        ("['std:label']", ("[](project:#", "e", ")"), &bare),
        ("[]", (":ref:`", "", "`"), &prefixed),
        ("[]", (":ref:`", "ex", "`"), &typed_so),
        ("[]", ("[](#", "en", ")"), &prefixed),
        ("[]", (":external:ref:`", "e", "`"), &bare),
        (
            "[]",
            ("[](inv:", "", ")"),
            &item("ext#env", None, "ext#env", place),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("namespace_incomplete_{at}");
        let (workspace, mut state) = server(&name, unprefixed, "python");

        // When
        let asked = (opened, typed, closed);
        let (items, is_incomplete) = shown((&workspace, &mut state), ("", &theirs), asked);

        // Then
        let what = format!("{unprefixed} {opened}{typed}");
        assert_eq!(items, std::slice::from_ref(expected), "{what}");
        assert!(is_incomplete, "{what}");
    }
}

#[test]
fn test_a_list_is_complete_where_each_item_is_typed_in_one_way() {
    // Given
    let (workspace, mut state) = server("namespace_complete", "[]", "python");
    for (opened, closed) in [(":ref:`", "`"), ("[](#", ")"), (":external+ext:ref:`", "`")] {
        let env = section("env", "Env");
        let (ours, theirs) = if opened.contains("ext") {
            ("", env.as_str())
        } else {
            (env.as_str(), "")
        };

        // When
        let (items, is_incomplete) = shown(
            (&workspace, &mut state),
            (ours, theirs),
            (opened, "e", closed),
        );

        // Then
        assert_eq!(items.len(), 1, "{opened}: {items:?}");
        assert!(!is_incomplete, "{opened}");
    }
}

#[test]
fn test_a_name_with_a_space_is_filtered_by_the_spelling_that_is_typed() {
    // Given
    let (workspace, mut state) = server("namespace_spaces", "[]", "python");
    let theirs = section("my sec", "Sec");
    let place = "Sec in ext.rst";
    let label = "ext:my sec";
    for ((opened, typed, closed), filter, inserted) in [
        (("[](#", "my", ")"), Some("my%20sec"), "ext:my%20sec"),
        (("[](#", "", ")"), Some("my%20sec"), "ext:my%20sec"),
        (("[](#", "ext:", ")"), Some("ext:my%20sec"), "ext:my%20sec"),
        (("[](#", "my%20s", ")"), Some("my%20sec"), "ext:my%20sec"),
        (("[](<#", "my", ">)"), Some("my sec"), label),
        (("[](<#", "ext:", ">)"), None, label),
        (("{ref}`", "my", "`"), Some("my sec"), label),
    ] {
        // When
        let asked = (opened, typed, closed);
        let (items, is_incomplete) = shown((&workspace, &mut state), ("", &theirs), asked);

        // Then
        let expected = item(label, filter, inserted, place);
        assert_eq!(items, [expected], "{opened}{typed}");
        assert!(is_incomplete, "{opened}{typed}");
    }

    // In an `inv:` link the name is behind another `#`.
    for (typed, label) in [("", "ext#my sec"), ("ext:", "ext:std:label#my sec")] {
        // When
        let asked = ("[](inv:", typed, ")");
        let (items, is_incomplete) = shown((&workspace, &mut state), ("", &theirs), asked);

        // Then
        let written = label.replace(' ', "%20");
        assert_eq!(items, [item(label, Some(&written), &written, place)]);
        assert!(is_incomplete, "{typed}");
    }
}

#[test]
fn test_a_name_is_not_offered_as_another_of_its_document() {
    // Given — `ours` has `x` and `ours:x`, and `ext` has `x`, `y` and `ext:y`
    let ours = section("x", "Our x") + &section(r"ours\:x", "Our colon");
    let theirs = section("x", "Their x") + &section("y", "Y") + &section(r"ext\:y", "Y colon");
    for (name, unprefixed, opened, expected) in [
        (
            "namespace_same_document",
            "['std:label']",
            ":ref:`",
            vec![
                item("ours:x", None, "ours:x", "Our colon in index.rst"),
                item("ext:x", Some("x"), "ext:x", "Their x in ext.rst"),
                item("ext:y", None, "ext:y", "Y colon in ext.rst"),
                item("y", None, "y", "Y in ext.rst"),
            ],
        ),
        (
            "namespace_same_document_any",
            "['std:label']",
            ":any:`",
            vec![
                item("index", None, "index", "Ours in index.rst"),
                item("ours:x", None, "ours:x", "Our colon in index.rst"),
                item("ext:x", Some("x"), "ext:x", "Their x in ext.rst"),
                item("ext:y", None, "ext:y", "Y colon in ext.rst"),
                item("y", None, "y", "Y in ext.rst"),
            ],
        ),
        (
            "namespace_same_document_external",
            "[]",
            ":external:ref:`",
            vec![
                item("ext:y", None, "ext:y", "Y colon in ext.rst"),
                item("x", None, "x", "Their x in ext.rst"),
                item("y", None, "y", "Y in ext.rst"),
            ],
        ),
        (
            "namespace_same_document_named",
            "[]",
            ":external+ext:ref:`",
            vec![
                item("ext:y", None, "ext:y", "Y colon in ext.rst"),
                item("x", None, "x", "Their x in ext.rst"),
                item("y", None, "y", "Y in ext.rst"),
            ],
        ),
    ] {
        let (workspace, mut state) = server(name, unprefixed, "python");

        // When
        let (mut items, _) = shown(
            (&workspace, &mut state),
            (&ours, &theirs),
            (opened, "", "`"),
        );

        // Then
        items.retain(|(label, ..)| !["ext", "notes"].contains(&label.as_str()));
        assert_eq!(items, expected, "{opened} {unprefixed}");
    }
}

#[test]
fn test_a_name_with_a_colon_is_offered_as_what_it_leads_to() {
    // Given — `ext:setup` is a label of `ours`, which hides `setup` of `ext`
    let (workspace, mut state) = server("namespace_completed_colon", "[]", "python");
    let section = |label: &str| format!(".. _{label}:\n\nA section\n---------\n\n");
    let title = "Names\n=====\n\n";
    let theirs = format!("{title}{}{}", section("setup"), section(r"a\:b"));
    let ours = format!("{title}{}", section(r"ext\:setup"));
    handle_notification(&mut state, workspace.change("ext.rst", 2, &theirs));
    let text = format!("{ours}:ref:``\n");
    handle_notification(&mut state, workspace.change("index.rst", 2, &text));
    let line = u32::try_from(ours.lines().count()).unwrap();

    // When
    let items = completed_items(&mut state, &workspace, "index.rst", (line, 6));

    // Then
    let offered: Vec<_> = items
        .iter()
        .map(|item| {
            let details = item.label_details.as_ref().unwrap();
            (item.label.as_str(), details.description.as_deref().unwrap())
        })
        .collect();
    assert_eq!(
        offered,
        [("ext:setup", "index.rst"), ("ext:a:b", "ext.rst")]
    );
}

#[test]
fn test_a_name_of_the_namespace_without_a_name_is_offered_only_where_it_resolves() {
    for (name, unprefixed, opened, expected) in [
        (
            "namespace_unnamed_prefixed",
            "[]",
            ":term:`",
            &["word-o"][..],
        ),
        (
            "namespace_unnamed_external",
            "[]",
            ":external:term:`",
            &["word-e"],
        ),
        (
            "namespace_unnamed_listed",
            "['std']",
            ":term:`",
            &["word-o", "word-e"],
        ),
        (
            "namespace_unnamed_equation",
            "['std']",
            ":eq:`",
            &["eq-o", "named-o"],
        ),
        ("namespace_unnamed_link", "[]", "[](inv:", &[]),
    ] {
        // Given
        let (workspace, mut state) = server_beside(name, "", unprefixed, "python");
        handle_notification(&mut state, workspace.change("index.rst", 2, &names("-o")));
        handle_notification(&mut state, workspace.change("ext.rst", 2, &names("-e")));
        handle_notification(&mut state, workspace.open("notes.md", "# Notes\n"));
        let (file, before) = if opened.starts_with('[') {
            ("notes.md", "# Notes\n\n".to_string())
        } else {
            ("index.rst", names("-o"))
        };
        let closed = if opened.starts_with('[') { ")" } else { "`" };
        let text = format!("{before}{opened}{closed}\n");
        handle_notification(&mut state, workspace.change(file, 3, &text));
        let line = u32::try_from(before.lines().count()).unwrap();
        let character = u32::try_from(opened.len()).unwrap();

        // When
        let items = completed_items(&mut state, &workspace, file, (line, character));

        // Then
        let labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, expected, "{opened} {unprefixed}");
    }
}
