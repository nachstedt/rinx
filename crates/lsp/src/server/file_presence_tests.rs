//! A file coming or going that a document names without being read: one a
//! Markdown link leads to, or a picture embedded in a page.

use super::bazel_manifest_tests::{bazel_workspace, granted, library, manifest};
use super::file_presence::embedded_on_disk;
use super::test_support::*;
use lsp_types::FileChangeType;

const CREATED: FileChangeType = FileChangeType::CREATED;
const DELETED: FileChangeType = FileChangeType::DELETED;
const CHANGED: FileChangeType = FileChangeType::CHANGED;

const CONF: &str = "extensions = ['myst_parser']\n";

/// A Sphinx project of the one document `index.md`, holding `text`, open and
/// rendered, with the codes it shows.
fn showing(name: &str, text: &str) -> (Workspace, ServerState, Vec<String>) {
    let (workspace, mut state) = scanned(name, &[("conf.py", CONF), ("index.md", text)]);
    let mut messages = handle_notification(&mut state, workspace.open("index.md", text));
    messages.extend(render_all(&mut state));
    let codes = workspace.codes_for(&messages, "index.md");
    (workspace, state, codes.unwrap_or_default())
}

/// The codes `file` shows once `changes` are reported in one notification, or
/// `None` when nothing is published for it.
fn reported(
    workspace: &Workspace,
    state: &mut ServerState,
    changes: &[(&str, FileChangeType)],
    file: &str,
) -> Option<Vec<String>> {
    let mut messages = handle_notification(state, workspace.watched(changes));
    messages.extend(render_all(state));
    workspace.codes_for(&messages, file)
}

fn broken() -> Vec<String> {
    vec!["link.broken-markdown".to_string()]
}

#[test]
fn test_a_linked_file_created_deleted_or_renamed_updates_the_link() {
    // Given
    let (workspace, mut state, codes) = showing("presence_link", "# Home\n\n[x](data.csv)\n");
    assert_eq!(codes, broken());
    let mut report = |changes: &[_]| reported(&workspace, &mut state, changes, "index.md");

    // When / Then
    workspace.write("data.csv", "a\n");
    assert_eq!(report(&[("data.csv", CREATED)]), Some(Vec::new()));
    workspace.rename("data.csv", "old.csv");
    let renamed = report(&[("data.csv", DELETED), ("old.csv", CREATED)]);
    assert_eq!(renamed, Some(broken()));
    workspace.rename("old.csv", "data.csv");
    let renamed = report(&[("old.csv", DELETED), ("data.csv", CREATED)]);
    assert_eq!(renamed, Some(Vec::new()));
    workspace.remove("data.csv");
    assert_eq!(report(&[("data.csv", DELETED)]), Some(broken()));
}

#[test]
fn test_a_directory_with_a_linked_file_created_or_deleted_updates_the_link() {
    // Given
    let text = "# Home\n\n[x](data/deep/a.csv)\n";
    let (workspace, mut state, codes) = showing("presence_directory", text);
    assert_eq!(codes, broken());
    let mut report = |changes: &[_]| reported(&workspace, &mut state, changes, "index.md");

    // When / Then — the watcher reports the directory alone
    workspace.write("data/deep/a.csv", "a\n");
    assert_eq!(report(&[("data", CREATED)]), Some(Vec::new()));
    workspace.remove("data");
    assert_eq!(report(&[("data", DELETED)]), Some(broken()));
}

#[test]
fn test_a_linked_file_above_the_source_root_updates_the_link() {
    // Given
    let text = "# Guide\n\n[x](../../LICENSE)\n";
    let files = [
        ("MODULE.bazel", ""),
        ("docs/conf.py", CONF),
        ("docs/guide/a.md", text),
    ];
    let (workspace, mut state) = scanned("presence_above", &files);
    handle_notification(&mut state, workspace.open("docs/guide/a.md", text));
    render_all(&mut state);
    let mut report = |changes: &[_]| reported(&workspace, &mut state, changes, "docs/guide/a.md");

    // When / Then
    workspace.write("LICENSE", "MIT\n");
    assert_eq!(report(&[("LICENSE", CREATED)]), Some(Vec::new()));
    workspace.remove("LICENSE");
    assert_eq!(report(&[("LICENSE", DELETED)]), Some(broken()));
}

/// Where case does not matter, the file is reported by another name than the
/// link's, and the disk still has it under the link's.
#[test]
fn test_the_disk_decides_about_a_link_not_the_name_reported() {
    // Given
    let (workspace, mut state, _) = showing("presence_case", "# Home\n\n[x](data.csv)\n");

    // When
    workspace.write("data.csv", "a\n");
    let codes = reported(&workspace, &mut state, &[("DATA.CSV", CREATED)], "index.md");

    // Then
    assert_eq!(codes, Some(Vec::new()));
}

#[test]
fn test_a_burst_of_reports_is_one_new_version_of_the_index() {
    // Given
    let text = "# Home\n\n[x](a.csv) [y](b.csv) [z](c.csv)\n";
    let (workspace, mut state, codes) = showing("presence_burst", text);
    assert_eq!(codes.len(), 3);
    let generation = project(&mut state, 0).generation();

    // When
    let files = ["a.csv", "b.csv", "c.csv"];
    for file in files {
        workspace.write(file, "a\n");
    }
    let mut messages = handle_notification(
        &mut state,
        workspace.watched(&files.map(|file| (file, CREATED))),
    );
    messages.extend(render_all(&mut state));

    // Then — one publish for all three
    assert_eq!(messages.len(), 1);
    assert_eq!(workspace.codes_for(&messages, "index.md"), Some(Vec::new()));
    assert_eq!(project(&mut state, 0).generation(), generation + 1);
}

#[test]
fn test_a_file_nothing_names_renders_nothing_again() {
    // Given
    let text = "# Home\n\n[x](data.csv)\n\n\n```{image} a.png\n:loading: embed\n```\n";
    let (workspace, mut state, _) = showing("presence_unrelated", text);
    let generation = project(&mut state, 0).generation();

    // When
    workspace.write("target/out.o", "binary");
    let changes = [("target", CREATED), ("target/out.o", CHANGED)];
    let codes = reported(&workspace, &mut state, &changes, "index.md");

    // Then
    assert_eq!(codes, None);
    assert_eq!(project(&mut state, 0).generation(), generation);
}

#[test]
fn test_a_manifest_decides_about_a_link_whatever_the_disk_has() {
    // Given — `declared.csv` is a download of the library but on no disk
    let text = "# Home\n\n[x](declared.csv) [y](other.csv)\n";
    let extra = serde_json::json!({"downloads": ["declared.csv"]});
    let manifest = manifest("//:site", vec![library("//:docs", &["index.md"], &extra)]);
    let files = [("index.md", text), ("site.lsp_manifest.json", &*manifest)];
    let workspace = bazel_workspace("presence_manifest", &files);
    let mut state = granted(&workspace);
    let mut messages = handle_notification(&mut state, workspace.open("index.md", text));
    messages.extend(render_all(&mut state));
    assert_eq!(workspace.codes_for(&messages, "index.md"), Some(broken()));
    let generation = project(&mut state, 0).generation();

    // When
    workspace.write("other.csv", "a\n");
    let changes = [("other.csv", CREATED), ("declared.csv", DELETED)];
    let codes = reported(&workspace, &mut state, &changes, "index.md");

    // Then
    assert_eq!(codes, None);
    assert_eq!(project(&mut state, 0).generation(), generation);
}

#[test]
fn test_an_embedded_image_created_or_deleted_updates_its_page() {
    // Given
    let rst = "Home\n====\n\n.. image:: img/a.svg\n   :loading: embed\n";
    let markdown = "# Home\n\n```{image} img/a.svg\n:loading: embed\n```\n";
    let unavailable = vec!["image.embed-unavailable".to_string()];

    for (file, text) in [("index.rst", rst), ("index.md", markdown)] {
        let conf = format!("{CONF}source_suffix = ['.rst', '.md']\n");
        let (workspace, mut state) = scanned("presence_image", &[("conf.py", &conf), (file, text)]);
        let mut messages = handle_notification(&mut state, workspace.open(file, text));
        messages.extend(render_all(&mut state));
        assert_eq!(
            workspace.codes_for(&messages, file),
            Some(unavailable.clone())
        );
        let mut report = |changes: &[_]| reported(&workspace, &mut state, changes, file);

        // When / Then
        workspace.write("img/a.svg", "<svg/>");
        assert_eq!(report(&[("img", CREATED)]), Some(Vec::new()), "{file}");
        workspace.remove("img/a.svg");
        let deleted = report(&[("img/a.svg", DELETED)]);
        assert_eq!(deleted, Some(unavailable.clone()), "{file}");
    }
}

/// What a document reads, it reads again: `watch_tests` has the other cases.
#[test]
fn test_an_included_file_created_in_a_new_directory_mends_its_reader() {
    for (index, text) in [
        "```{include} part/a.txt\n```\n",
        "```{literalinclude} part/a.txt\n```\n",
        "```{uml} part/a.txt\n```\n",
        "```{eval-rst}\n.. include:: part/a.txt\n```\n",
        "```{eval-rst}\n.. literalinclude:: part/a.txt\n```\n",
    ]
    .iter()
    .enumerate()
    {
        // Given
        let text = format!("# Home\n\n{text}");
        let (workspace, mut state, codes) = showing(&format!("presence_read_{index}"), &text);
        assert_eq!(codes.len(), 1, "{text}: {codes:?}");

        // When
        workspace.write("part/a.txt", "Text\n");
        let codes = reported(&workspace, &mut state, &[("part", CREATED)], "index.md");

        // Then
        assert_eq!(codes, Some(Vec::new()), "{text}");
    }
}

/// All that a client which does not watch files gets.
#[test]
fn test_opening_a_document_looks_for_the_linked_files_again() {
    // Given
    let text = "# Home\n\n[x](data.csv)\n";
    let (workspace, mut state, codes) = showing("presence_reopened", text);
    assert_eq!(codes, broken());

    // When
    handle_notification(&mut state, workspace.close("index.md"));
    workspace.write("data.csv", "a\n");
    let mut messages = handle_notification(&mut state, workspace.open("index.md", text));
    messages.extend(render_all(&mut state));

    // Then
    assert_eq!(workspace.codes_for(&messages, "index.md"), Some(Vec::new()));
}

#[test]
fn test_typing_does_not_look_for_the_linked_files() {
    // Given
    let text = "# Home\n\n[x](data.csv)\n";
    let (workspace, mut state, _) = showing("presence_typing", text);

    // When — a word more, which the index does not hold
    workspace.write("data.csv", "a\n");
    let typed = workspace.change("index.md", 2, &format!("{text}\nWord\n"));
    let mut messages = handle_notification(&mut state, typed);
    messages.extend(render_all(&mut state));

    // Then
    assert_eq!(workspace.codes_for(&messages, "index.md"), Some(broken()));
}

#[test]
fn test_a_link_that_leads_to_a_new_file_is_no_use_of_a_label_any_more() {
    // Given — `there` is a label while there is no such file
    let text = "(there)=\n# Home\n\n[x](there)\n";
    let (workspace, mut state, codes) = showing("presence_label", text);
    assert!(codes.is_empty(), "{codes:?}");
    let uses = |state: &mut ServerState| {
        references_at(state, workspace.uri("index.md"), 0, 2, false).map_or(0, |uses| uses.len())
    };
    assert_eq!(uses(&mut state), 1);

    // When
    workspace.write("there", "a\n");
    handle_notification(&mut state, workspace.watched(&[("there", CREATED)]));

    // Then
    assert_eq!(uses(&mut state), 0);
}

#[test]
fn test_embedded_on_disk_has_the_pictures_there_above_the_source_root_too() {
    // Given
    let embed = |file: &str| format!(".. image:: {file}\n   :loading: embed\n\n");
    let embeds = ["a.png", "../b.png", "gone.png"].map(embed).concat();
    let text = format!("Home\n====\n\n{embeds}.. image:: linked.png\n");
    let files = [
        ("MODULE.bazel", ""),
        ("docs/conf.py", ""),
        ("docs/index.rst", &*text),
        ("docs/a.png", ""),
        ("docs/linked.png", ""),
        ("b.png", ""),
    ];
    let (workspace, mut state) = scanned("presence_embedded", &files);
    handle_notification(&mut state, workspace.open("docs/index.rst", &text));
    let tracked = state.tracked.values().next().expect("the open document");
    let project = &state.projects[&tracked.project.expect("its project")];

    // When
    let found = embedded_on_disk(&tracked.parsed.document, project);

    // Then
    let expected = ["../b.png", "a.png"].map(std::path::PathBuf::from);
    assert_eq!(found.images, expected.into());
}

/// Some editors send one notification per file, as Emacs does. A lookup for
/// each would find the file there and gone in turn, and change the index as
/// often.
#[test]
fn test_many_notifications_in_a_row_cost_one_lookup() {
    // Given
    let text = "# Home\n\n[x](data.csv)\n";
    let (workspace, mut state, _) = showing("presence_series", text);
    let generation = project(&mut state, 0).generation();

    // When
    for _ in 0..50 {
        workspace.write("data.csv", "a\n");
        handle_notification(&mut state, workspace.watched(&[("data.csv", CREATED)]));
        workspace.remove("data.csv");
        handle_notification(&mut state, workspace.watched(&[("data.csv", DELETED)]));
    }
    workspace.write("data.csv", "a\n");
    let codes = reported(&workspace, &mut state, &[("data.csv", CREATED)], "index.md");

    // Then
    assert_eq!(codes, Some(Vec::new()));
    assert_eq!(project(&mut state, 0).generation(), generation + 1);
}

#[test]
fn test_a_request_between_notifications_has_the_current_answer() {
    // Given — `there` is a label while there is no such file
    let text = "(there)=\n# Home\n\n[x](there)\n";
    let (workspace, mut state, _) = showing("presence_request", text);
    let noise = || workspace.watched(&[("target/a.o", CHANGED)]);

    for expected in [0, 1, 0] {
        // When
        if expected == 0 {
            workspace.write("there", "a\n");
        } else {
            workspace.remove("there");
        }
        handle_notification(&mut state, workspace.watched(&[("there", CHANGED)]));
        handle_notification(&mut state, noise());
        let uses = references_at(&mut state, workspace.uri("index.md"), 0, 2, false);

        // Then
        assert_eq!(uses.map_or(0, |uses| uses.len()), expected);
    }
}

/// A client may join a deletion and a creation into one change.
#[test]
fn test_a_file_reported_as_changed_may_be_a_new_one() {
    // Given — the index is folded by an edit while the file is gone
    let text = "# Home\n\n[x](data.csv)\n";
    let (workspace, mut state, _) = showing("presence_joined", text);
    let more = format!("{text}\n## More\n");
    handle_notification(&mut state, workspace.change("index.md", 2, &more));
    render_all(&mut state);

    // When
    workspace.write("data.csv", "a\n");
    let codes = reported(&workspace, &mut state, &[("data.csv", CHANGED)], "index.md");

    // Then
    assert_eq!(codes, Some(Vec::new()));
}

#[test]
fn test_correcting_how_far_a_link_climbs_mends_it() {
    // Given — the file is above the source root, in the workspace
    let wrong = "# Guide\n\n[x](../../../LICENSE)\n";
    let right = "# Guide\n\n[x](../../LICENSE)\n";
    let files = [
        ("MODULE.bazel", ""),
        ("docs/conf.py", CONF),
        ("docs/guide/a.md", wrong),
        ("LICENSE", "MIT\n"),
    ];
    let (workspace, mut state) = scanned("presence_climb", &files);
    let mut messages = handle_notification(&mut state, workspace.open("docs/guide/a.md", wrong));
    messages.extend(render_all(&mut state));
    assert_eq!(
        workspace.codes_for(&messages, "docs/guide/a.md"),
        Some(broken())
    );

    for (version, text, expected) in [(2, right, Vec::new()), (3, wrong, broken())] {
        // When
        let edit = workspace.change("docs/guide/a.md", version, text);
        let mut messages = handle_notification(&mut state, edit);
        messages.extend(render_all(&mut state));

        // Then
        assert_eq!(
            workspace.codes_for(&messages, "docs/guide/a.md"),
            Some(expected)
        );
    }
}
