//! Bazel projects: who is asked for manifests, what an answer changes about
//! the documents, which site a shared document belongs to, and when the
//! client is asked again. The manifests are written by hand, as
//! `rules/site.bzl` would write them, naming only source files.

use super::bazel_manifests::{
    BAZEL_MANIFESTS_CHANGED_METHOD, BAZEL_MANIFESTS_METHOD, ManifestSource,
};
use lsp_types::{GotoDefinitionResponse, Position};

use super::test_support::*;

/// A schema declaring the `req` entity type.
const SCHEMA: &str = "[[entity_type]]\nname = \"req\"\n";
/// A document using it, which is an unknown directive without the schema.
const REQ_DOC: &str = "Requirements\n============\n\n.. req::\n   :id: R_1\n";

/// A library of the label `label` listing `srcs`, with `extra` fields.
pub(super) fn library(label: &str, srcs: &[&str], extra: &serde_json::Value) -> serde_json::Value {
    let mut library = serde_json::json!({
        "label": label,
        "srcs": srcs.iter().map(|src| serde_json::json!({"source": src, "path": src})).collect::<Vec<_>>(),
        "parse_data": [],
        "default_domain": "py",
        "default_role": null,
        "rst_prolog": null,
        "rst_epilog": null,
        "entity_schema": null,
    });
    if let (Some(fields), Some(extra)) = (library.as_object_mut(), extra.as_object()) {
        fields.extend(extra.clone());
    }
    library
}

/// The manifest of the site `label`, collecting `libraries`.
pub(super) fn manifest(label: &str, libraries: Vec<serde_json::Value>) -> String {
    serde_json::json!({
        "version": 3,
        "site": {"label": label, "config": {"source": "rinx.toml"}, "entity_schema": null},
        "inventories": [],
        "libraries": serde_json::Value::Array(libraries),
    })
    .to_string()
}

/// A Bazel workspace holding `files` besides its `MODULE.bazel` and an
/// empty `rinx.toml`.
pub(super) fn bazel_workspace(name: &str, files: &[(&str, &str)]) -> Workspace {
    let workspace = Workspace::new(name, files);
    workspace.write("MODULE.bazel", "module(name = \"docs\")\n");
    workspace.write("rinx.toml", "");
    workspace
}

/// A server over `workspace` coming by manifests through `source`, with the
/// scan's result taken — and the messages that brought about.
pub(super) fn scanned_with(
    workspace: &Workspace,
    source: ManifestSource,
) -> (ServerState, Vec<Message>) {
    let (state, _) = workspace.server(false);
    let mut state = state.with_bazel_manifests(source);
    let messages = state.on_scan_event(workspace.scanned());
    (state, messages)
}

/// The `rinx/bazelManifests` requests among `messages`.
pub(super) fn manifest_requests(messages: &[Message]) -> Vec<Request> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::Request(request) if request.method == BAZEL_MANIFESTS_METHOD => {
                Some(request.clone())
            }
            _ => None,
        })
        .collect()
}

/// The answer to `request` naming `manifests` in `workspace`.
pub(super) fn answer(workspace: &Workspace, request: &Request, manifests: &[&str]) -> Response {
    let manifests: Vec<String> = manifests
        .iter()
        .map(|manifest| workspace.root.join(manifest).to_string_lossy().into_owned())
        .collect();
    Response::new_ok(
        request.id.clone(),
        serde_json::json!({ "manifests": manifests }),
    )
}

/// The codes `file`, holding `text`, shows when opened in `state`.
fn opened_codes(
    state: &mut ServerState,
    workspace: &Workspace,
    file: &str,
    text: &str,
) -> Vec<String> {
    let opened = handle_notification(state, workspace.open(file, text));
    workspace.codes_for(&opened, file).unwrap_or_default()
}

#[test]
fn test_a_site_finds_in_an_inventory_what_its_rinx_toml_lists() {
    // Given — of the entity types, only the schema's can be listed
    let text = "Home\n====\n\n:py:class:`dict` :py:class:`python:dict`\n";
    for (name, listed, expected) in [
        ("bazel_unprefixed", "['py', 'entity:req']", &[][..]),
        (
            "bazel_prefixed",
            "['std', 'entity:req']",
            &["link.broken-object"],
        ),
    ] {
        let workspace = bazel_workspace(name, &[("index.rst", text), ("schema.toml", SCHEMA)]);
        workspace.write("rinx.toml", &format!("unprefixed_types = {listed}\n"));
        write_python_inventory(
            &workspace.root.join("python.inv"),
            &[("dict", "py:class", "library/stdtypes.html#$")],
        );
        let docs = library("//:docs", &["index.rst"], &serde_json::json!({}));
        let mut site: serde_json::Value =
            serde_json::from_str(&manifest("//:site", vec![docs])).unwrap();
        site["site"]["entity_schema"] = serde_json::json!({"source": "schema.toml"});
        site["inventories"] = serde_json::json!([{
            "name": "python",
            "base_url": "https://docs.python.org/3/",
            "file": {"source": "python.inv"},
        }]);
        workspace.write("site.json", &site.to_string());
        let (mut state, asked) = scanned_with(&workspace, ManifestSource::AskClient);
        let request = manifest_requests(&asked).remove(0);

        // When
        let answered = state.on_response(&answer(&workspace, &request, &["site.json"]));
        state.on_scan_event(workspace.scanned());
        handle_notification(&mut state, workspace.open("index.rst", text));
        let rendered = render_all(&mut state);

        // Then
        assert_eq!(shown(&answered), [""; 0]);
        let codes = workspace
            .codes_for(&rendered, "index.rst")
            .unwrap_or_default();
        assert_eq!(codes, expected, "{listed}");
    }
}

/// The `window/showMessage` texts among `messages`.
fn shown(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::Notification(notification) if notification.method == "window/showMessage" => {
                notification.params["message"].as_str().map(str::to_string)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn test_a_client_passing_the_option_is_asked_about_a_bazel_folder() {
    // Given
    let workspace = bazel_workspace("bazel_asked", &[("index.rst", "Home\n====\n")]);

    // When
    let (_, messages) = scanned_with(&workspace, ManifestSource::AskClient);

    // Then
    let requests = manifest_requests(&messages);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].params,
        serde_json::json!({"folder": workspace.uri("").as_str().trim_end_matches('/')})
    );
}

#[test]
fn test_no_client_is_asked_about_a_folder_without_bazel_or_without_the_option() {
    // Given
    let plain = Workspace::new("bazel_not_bazel", &[("index.rst", "Home\n====\n")]);
    let bazel = bazel_workspace("bazel_no_option", &[("index.rst", "Home\n====\n")]);

    // When
    let (_, plain_messages) = scanned_with(&plain, ManifestSource::AskClient);
    let (_, bazel_messages) = scanned_with(&bazel, ManifestSource::Off);

    // Then
    assert!(manifest_requests(&plain_messages).is_empty());
    assert!(manifest_requests(&bazel_messages).is_empty());
}

#[test]
fn test_an_answer_parses_each_document_with_its_librarys_settings() {
    // Given one library declaring entities and one that does not
    let workspace = bazel_workspace(
        "bazel_libraries",
        &[
            ("reqs/index.rst", REQ_DOC),
            ("reqs/entities.toml", SCHEMA),
            ("other/index.rst", REQ_DOC),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library(
                            "//reqs:docs",
                            &["reqs/index.rst"],
                            &serde_json::json!({"entity_schema": {"source": "reqs/entities.toml", "path": "reqs/entities.toml"}}),
                        ),
                        library("//other:docs", &["other/index.rst"], &serde_json::json!({})),
                    ],
                ),
            ),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    assert_eq!(
        opened_codes(&mut state, &workspace, "reqs/index.rst", REQ_DOC),
        ["directive.unknown"],
        "before the answer, the folder knows no schema"
    );

    // When
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));

    // Then
    let changed = handle_notification(&mut state, workspace.change("reqs/index.rst", 2, REQ_DOC));
    assert_eq!(
        workspace.codes_for(&changed, "reqs/index.rst"),
        Some(vec![])
    );
    assert_eq!(
        opened_codes(&mut state, &workspace, "other/index.rst", REQ_DOC),
        ["directive.unknown"]
    );
}

#[test]
fn test_a_file_no_manifest_lists_stays_the_folders() {
    // Given
    let workspace = bazel_workspace(
        "bazel_unlisted",
        &[
            ("listed.rst", "Listed\n======\n"),
            ("README.rst", "Readme\n======\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library("//:docs", &["listed.rst"], &serde_json::json!({}))],
                ),
            ),
        ],
    );

    // When
    let (state, _) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // Then
    let (listed, _) = state
        .locate(&workspace.root.join("listed.rst"))
        .expect("listed");
    let (readme, _) = state
        .locate(&workspace.root.join("README.rst"))
        .expect("the folder's");
    assert_ne!(listed, readme);
    let documents = |id| {
        state.projects[&id]
            .documents()
            .map(|(doc_path, _)| doc_path.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(documents(listed), ["listed.rst"]);
    assert_eq!(documents(readme), ["README.rst"]);
}

#[test]
fn test_a_document_two_sites_list_belongs_to_the_preferred_site_else_the_first() {
    // Given two sites listing `shared.rst`, `//b` preferred
    let workspace = bazel_workspace(
        "bazel_shared",
        &[
            ("shared.rst", "Shared\n======\n"),
            (
                "a.lsp_manifest.json",
                &manifest(
                    "//a:site",
                    vec![library("//a:docs", &["shared.rst"], &serde_json::json!({}))],
                ),
            ),
            (
                "b.lsp_manifest.json",
                &manifest(
                    "//b:site",
                    vec![library("//b:docs", &["shared.rst"], &serde_json::json!({}))],
                ),
            ),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let site_of = |state: &ServerState| {
        let (id, _) = state
            .locate(&workspace.root.join("shared.rst"))
            .expect("a project");
        match &state.projects[&id].model().source {
            crate::project::ProjectSource::Bazel { site, .. } => site.clone(),
            other => panic!("{other:?}"),
        }
    };

    // When — preferring //b
    let request = &manifest_requests(&messages)[0];
    let mut preferred = answer(
        &workspace,
        request,
        &["a.lsp_manifest.json", "b.lsp_manifest.json"],
    );
    if let Ok(result) = preferred.response_result.as_mut() {
        result["preferredSite"] = serde_json::json!("//b:site");
    }
    state.on_response(&preferred);

    // Then
    assert_eq!(site_of(&state), "//b:site");

    // When — preferring none
    let asked = state.on_bazel_manifests_changed();
    let request = &manifest_requests(&asked)[0];
    state.on_response(&answer(
        &workspace,
        request,
        &["b.lsp_manifest.json", "a.lsp_manifest.json"],
    ));

    // Then the first by label
    assert_eq!(site_of(&state), "//a:site");
}

#[test]
fn test_a_file_the_library_does_not_declare_is_refused_as_in_the_build() {
    // Given `part.rst` declared by one library and not by the other
    let text = "Title\n=====\n\n.. include:: part.rst\n\n.. uml:: part.rst\n";
    let workspace = bazel_workspace(
        "bazel_parse_data",
        &[
            ("a/index.rst", text),
            ("a/part.rst", "Part.\n"),
            ("b/index.rst", text),
            ("b/part.rst", "Part.\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library(
                            "//a:docs",
                            &["a/index.rst"],
                            &serde_json::json!({"parse_data": ["a/part.rst"], "diagrams": true}),
                        ),
                        library(
                            "//b:docs",
                            &["b/index.rst"],
                            &serde_json::json!({"diagrams": true}),
                        ),
                    ],
                ),
            ),
        ],
    );
    let (mut state, _) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // When / Then
    assert_eq!(
        opened_codes(&mut state, &workspace, "a/index.rst", text),
        Vec::<String>::new()
    );
    assert_eq!(
        opened_codes(&mut state, &workspace, "b/index.rst", text),
        ["include.file-unreadable", "uml.file-unreadable"]
    );
}

#[test]
fn test_a_mistake_in_a_generated_fragment_is_shown_in_the_generated_file() {
    // Given `part.rst`, lying below the execution root only
    let text = "Title\n=====\n\n.. include:: part.rst\n";
    let generated = "bazel-out/k8-fastbuild/bin/a/part.rst";
    let workspace = bazel_workspace(
        "bazel_generated_parse_data",
        &[
            ("a/index.rst", text),
            (generated, "\n.. nonsense::\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library(
                        "//a:docs",
                        &["a/index.rst"],
                        &serde_json::json!({
                            "parse_data": ["a/part.rst"],
                            "relocated": {"a/part.rst": {"generated": generated}},
                        }),
                    )],
                ),
            ),
        ],
    );
    let (mut state, _) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // When
    let opened = handle_notification(&mut state, workspace.open("a/index.rst", text));

    // Then
    assert_eq!(
        workspace.codes_for(&opened, generated),
        Some(vec!["directive.unknown".to_string()])
    );
    assert_eq!(workspace.codes_for(&opened, "a/part.rst"), None);
}

#[test]
fn test_a_generated_document_is_named_and_read_from_its_workspace_path() {
    // Given `a/made.rst`, lying below the execution root only, which names a
    // source file, a generated one, an undeclared one and a source document
    let made = "Made\n====\n\n.. include:: part.rst\n\n.. csv-table::\n   :file: rows.csv\n\n\
                .. include:: undeclared.rst\n\n:doc:`index`\n";
    let index = "Title\n=====\n\n:doc:`made`\n\n.. toctree::\n\n   made\n";
    let generated = "bazel-out/k8-fastbuild/bin/a/made.rst";
    let rows = "bazel-out/k8-fastbuild/bin/a/rows.csv";
    let workspace = bazel_workspace(
        "bazel_generated_document",
        &[
            ("a/index.rst", index),
            ("a/part.rst", "Part.\n"),
            ("a/undeclared.rst", "Part.\n"),
            (generated, made),
            (rows, "a, b\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library(
                        "//a:docs",
                        &["a/index.rst"],
                        &serde_json::json!({
                            "srcs": [
                                {"source": "a/index.rst", "path": "a/index.rst"},
                                {"generated": generated, "path": "a/made.rst"},
                            ],
                            "allowed_docs": ["a/index.rst", "a/made.rst"],
                            "parse_data": ["a/part.rst", "a/rows.csv"],
                            "relocated": {"a/rows.csv": {"generated": rows}},
                        }),
                    )],
                ),
            ),
        ],
    );
    let (mut state, _) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // When
    let index_codes = opened_codes(&mut state, &workspace, "a/index.rst", index);
    let made_codes = opened_codes(&mut state, &workspace, generated, made);

    // Then — only the file the build would not find is reported
    assert_eq!(index_codes, Vec::<String>::new());
    assert_eq!(made_codes, ["include.file-unreadable"]);
}

#[test]
fn test_a_site_with_a_library_of_another_module_is_read_as_it_is_built() {
    // Given the document `guide/a.rst` of `extdocs`, whose paths start in its
    // own repository, and a page here linking to it
    let theirs = "A\n=\n\n.. _theirs:\n\nPart\n----\n\n:doc:`/b` :doc:`extdocs:/b` :doc:`/index` \
                  :doc:`maindocs:/index`\n\n.. image:: /a.png\n\n.. image:: ../ours.png\n\n.. include:: extdocs:/part.rst\n";
    let index = "Home\n====\n\n:ref:`theirs` :ref:`lost` :doc:`extdocs:/b` :doc:`typo:/b`\n\n\
                 .. toctree::\n\n   extdocs:/guide/a\n   /_external/extdocs/b\n";
    let located = |path: &str| {
        serde_json::json!({
            "source": format!("../extdocs+/{path}"), "path": format!("_external/extdocs/{path}"),
        })
    };
    let extdocs = serde_json::json!({
        "srcs": [located("guide/a.rst"), located("b.rst")],
        "parse_data": ["_external/extdocs/part.rst"],
        "images": ["_external/extdocs/a.png"],
        "relocated": {"_external/extdocs/part.rst": {"source": "../extdocs+/part.rst"}},
        "allowed_docs": ["_external/extdocs/guide/a.rst", "_external/extdocs/b.rst"],
    });
    let ours = serde_json::json!({
        "images": ["ours.png"],
        "allowed_docs": [
            "index.rst", "_external/extdocs/guide/a.rst", "_external/extdocs/b.rst",
        ],
    });
    let libraries = vec![
        library("//:docs", &["index.rst"], &ours),
        library("@@extdocs+//:docs", &[], &extdocs),
    ];
    let manifest = manifest("//:site", libraries)
        .replace("\"config\"", "\"module\": \"maindocs\", \"config\"");
    let workspace = bazel_workspace(
        "bazel_another_module",
        &[
            ("index.rst", index),
            ("external/extdocs+/guide/a.rst", theirs),
            ("external/extdocs+/b.rst", "B\n=\n\n:doc:`guide/a`\n"),
            ("external/extdocs+/part.rst", "Part.\n"),
            ("site.lsp_manifest.json", &manifest),
        ],
    );
    let mut state = granted(&workspace);

    // When
    let their_file = "external/extdocs+/guide/a.rst";
    handle_notification(&mut state, workspace.open("index.rst", index));
    handle_notification(&mut state, workspace.open(their_file, theirs));
    let rendered = render_all(&mut state);
    let codes = |file: &str| workspace.codes_for(&rendered, file).expect("a report");

    // Then — what leads nowhere is the label nobody defines, the module nobody
    // has, the path not to be written so, the page that only this repository has,
    // and the picture that only this one declares
    assert_eq!(
        codes("index.rst"),
        [
            "link.broken-ref",
            "link.broken-doc",
            "toctree.missing-document",
            "toctree.undeclared-dependency"
        ]
    );
    assert_eq!(codes(their_file), ["link.broken-doc", "image.undeclared"]);

    // When — asking where a path into either module leads
    let mut leads_to = |file: &str, text: &str, reference: &str| {
        let line = text.lines().position(|line| line.contains(reference));
        let line = line.expect("the reference is written");
        let column = text.lines().nth(line).unwrap().find(reference).unwrap() + 2;
        let place = Position::new(line.try_into().unwrap(), column.try_into().unwrap());
        state.definition(&workspace.uri(file), place)
    };

    // Then
    for (file, text, reference, expected) in [
        ("index.rst", index, "extdocs:/b", "external/extdocs+/b.rst"),
        ("index.rst", index, "extdocs:/guide/a", their_file),
        (their_file, theirs, "extdocs:/b", "external/extdocs+/b.rst"),
        (their_file, theirs, "maindocs:/index", "index.rst"),
    ] {
        let Some(GotoDefinitionResponse::Scalar(found)) = leads_to(file, text, reference) else {
            panic!("{reference} in {file} leads to one place");
        };
        assert_eq!(found.uri, workspace.uri(expected), "{reference} in {file}");
    }
}

#[test]
fn test_a_prolog_mistake_is_shown_in_the_prolog() {
    // Given
    let workspace = bazel_workspace(
        "bazel_prolog",
        &[
            ("index.rst", "Home\n====\n"),
            ("prolog.rst", "\n.. nonsense::\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library(
                        "//:docs",
                        &["index.rst"],
                        &serde_json::json!({"rst_prolog": {"source": "prolog.rst"}}),
                    )],
                ),
            ),
        ],
    );
    let (mut state, _) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // When
    let opened = handle_notification(&mut state, workspace.open("index.rst", "Home\n====\n"));

    // Then
    assert_eq!(workspace.codes_for(&opened, "index.rst"), Some(vec![]));
    assert_eq!(
        workspace.codes_for(&opened, "prolog.rst"),
        Some(vec!["directive.unknown".to_string()])
    );
}

#[test]
fn test_the_changed_notification_asks_again_and_keeps_the_projects_meanwhile() {
    // Given an answered folder
    let workspace = bazel_workspace(
        "bazel_changed",
        &[
            ("index.rst", "Home\n====\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library("//:docs", &["index.rst"], &serde_json::json!({}))],
                ),
            ),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));
    let bazel_projects = |state: &ServerState| {
        state
            .projects
            .values()
            .filter(|project| {
                matches!(
                    project.model().source,
                    crate::project::ProjectSource::Bazel { .. }
                )
            })
            .count()
    };

    // When
    let asked = handle_notification(
        &mut state,
        Notification::new(
            BAZEL_MANIFESTS_CHANGED_METHOD.to_string(),
            serde_json::json!(null),
        ),
    );

    // Then
    assert_eq!(manifest_requests(&asked).len(), 1);
    assert_eq!(bazel_projects(&state), 1);
}

#[test]
fn test_the_status_names_each_site() {
    // Given
    let workspace = bazel_workspace(
        "bazel_status",
        &[
            ("index.rst", "Home\n====\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//docs:site",
                    vec![library(
                        "//docs:docs",
                        &["index.rst"],
                        &serde_json::json!({}),
                    )],
                ),
            ),
        ],
    );

    // When
    let (_, messages) = scanned_with(
        &workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    );

    // Then
    let last = statuses(&messages).pop().expect("a status");
    assert_eq!(
        last["projects"],
        serde_json::json!([{"kind": "bazel", "site": "//docs:site"}])
    );
}

#[test]
fn test_an_unreadable_manifest_is_shown_once_and_the_folder_stays_a_folder() {
    // Given
    let workspace = bazel_workspace("bazel_unreadable", &[("index.rst", "Home\n====\n")]);
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];

    // When
    let replies = state
        .on_bazel_manifests_response(&answer(&workspace, request, &["missing.lsp_manifest.json"]))
        .expect("an answer to the request");
    let again = state.reload_folder(0);

    // Then
    let shown = shown(&replies);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].contains("missing.lsp_manifest.json"), "{shown:?}");
    assert!(self::shown(&again).is_empty());
    assert!(state.locate(&workspace.root.join("index.rst")).is_some());
}

/// What `file` shows in `messages`: each diagnostic's code and severity.
pub(super) fn shown_for(
    workspace: &Workspace,
    messages: &[Message],
    file: &str,
) -> Vec<(String, lsp_types::DiagnosticSeverity)> {
    let uri = workspace.uri(file);
    messages
        .iter()
        .filter(|message| {
            matches!(message, Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics")
        })
        .map(published)
        .filter(|params| params.uri == uri)
        .last()
        .map(|params| {
            params
                .diagnostics
                .iter()
                .filter_map(|diagnostic| match (&diagnostic.code, diagnostic.severity) {
                    (Some(NumberOrString::String(code)), Some(severity)) => {
                        Some((code.clone(), severity))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A server over `workspace`, granted its `site.lsp_manifest.json`, with the
/// scan's result taken.
pub(super) fn granted(workspace: &Workspace) -> ServerState {
    scanned_with(
        workspace,
        ManifestSource::Granted(vec![workspace.root.join("site.lsp_manifest.json")]),
    )
    .0
}

/// An index whose toctree names `guide`, under a `.. noqa:` silencing
/// everything.
const INDEX_LISTING_GUIDE: &str = ".. noqa\n\n.. toctree::\n\n   guide\n";

#[test]
fn test_a_toctree_entry_outside_the_librarys_deps_is_an_error_no_noqa_silences() {
    // Given — `guide.rst` is the site's, but of a library `//:index` does not
    // depend on
    let workspace = bazel_workspace(
        "bazel_undeclared_toctree",
        &[
            ("index.rst", INDEX_LISTING_GUIDE),
            ("guide.rst", "Guide\n=====\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library(
                            "//:index",
                            &["index.rst"],
                            &serde_json::json!({"allowed_docs": ["index.rst"]}),
                        ),
                        library("//:guide", &["guide.rst"], &serde_json::json!({})),
                    ],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);

    // When
    let opened = handle_notification(&mut state, workspace.open("index.rst", INDEX_LISTING_GUIDE));

    // Then
    assert_eq!(
        shown_for(&workspace, &opened, "index.rst"),
        [(
            "toctree.undeclared-dependency".to_string(),
            lsp_types::DiagnosticSeverity::ERROR
        )]
    );
}

#[test]
fn test_a_toctree_entry_the_deps_declare_shows_nothing() {
    // Given
    let workspace = bazel_workspace(
        "bazel_declared_toctree",
        &[
            ("index.rst", INDEX_LISTING_GUIDE),
            ("guide.rst", "Guide\n=====\n"),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library(
                            "//:index",
                            &["index.rst"],
                            &serde_json::json!({"allowed_docs": ["index.rst", "guide.rst"]}),
                        ),
                        library("//:guide", &["guide.rst"], &serde_json::json!({})),
                    ],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);

    // When
    let opened = handle_notification(&mut state, workspace.open("index.rst", INDEX_LISTING_GUIDE));

    // Then
    assert_eq!(shown_for(&workspace, &opened, "index.rst"), []);
}

#[test]
fn test_two_documents_of_one_name_are_an_error() {
    // Given — two libraries, each writing `guide.html`
    let text = ":orphan:\n";
    let workspace = bazel_workspace(
        "bazel_one_page_for_two",
        &[
            ("guide.rst", text),
            ("guide.md", text),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library("//:rst", &["guide.rst"], &serde_json::json!({})),
                        library("//:md", &["guide.md"], &serde_json::json!({})),
                    ],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);
    handle_notification(&mut state, workspace.open("guide.rst", text));

    // When
    let rendered = render_all(&mut state);

    // Then
    assert_eq!(
        shown_for(&workspace, &rendered, "guide.rst"),
        [(
            "document.duplicate-name".to_string(),
            lsp_types::DiagnosticSeverity::ERROR
        )]
    );
}

#[test]
fn test_a_folder_without_its_manifest_checks_no_declaration() {
    // Given — the same undeclared entry, but no manifest granted
    let workspace = bazel_workspace(
        "bazel_no_declarations",
        &[
            ("index.rst", INDEX_LISTING_GUIDE),
            ("guide.rst", "Guide\n=====\n"),
        ],
    );
    let (mut state, _) = scanned_with(&workspace, ManifestSource::Off);

    // When
    let opened = handle_notification(&mut state, workspace.open("index.rst", INDEX_LISTING_GUIDE));

    // Then
    assert_eq!(shown_for(&workspace, &opened, "index.rst"), []);
}

#[test]
fn test_a_document_no_library_lists_shows_both_the_build_failure_and_the_missing_document() {
    // Given
    let text = ".. toctree::\n\n   gone\n";
    let workspace = bazel_workspace(
        "bazel_toctree_gone",
        &[
            ("index.rst", text),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library(
                        "//:index",
                        &["index.rst"],
                        &serde_json::json!({"allowed_docs": ["index.rst"]}),
                    )],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let rendered = render_all(&mut state);

    // Then
    assert_eq!(
        shown_for(&workspace, &rendered, "index.rst"),
        [
            (
                "toctree.missing-document".to_string(),
                lsp_types::DiagnosticSeverity::WARNING
            ),
            (
                "toctree.undeclared-dependency".to_string(),
                lsp_types::DiagnosticSeverity::ERROR
            ),
        ]
    );
}

#[test]
fn test_assets_count_as_declared_by_any_library_of_the_site() {
    // Given — the image is the other library's, the download nobody's
    let text = ".. image:: logo.png\n\nGet :download:`data.csv`.\n";
    let workspace = bazel_workspace(
        "bazel_assets",
        &[
            ("index.rst", text),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library(
                            "//:index",
                            &["index.rst"],
                            &serde_json::json!({"allowed_docs": ["index.rst"]}),
                        ),
                        library(
                            "//:pictures",
                            &[],
                            &serde_json::json!({"images": ["logo.png"]}),
                        ),
                    ],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);

    // When
    let opened = handle_notification(&mut state, workspace.open("index.rst", text));

    // Then
    assert_eq!(
        shown_for(&workspace, &opened, "index.rst"),
        [(
            "download.undeclared".to_string(),
            lsp_types::DiagnosticSeverity::ERROR
        )]
    );
}

#[test]
fn test_a_diagram_needs_its_librarys_opt_in() {
    // Given
    let text = ".. plantuml::\n\n   A -> B\n";
    let workspace = bazel_workspace(
        "bazel_diagrams",
        &[
            ("plain.rst", text),
            ("drawn.rst", text),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![
                        library("//:plain", &["plain.rst"], &serde_json::json!({})),
                        library(
                            "//:drawn",
                            &["drawn.rst"],
                            &serde_json::json!({"diagrams": true}),
                        ),
                    ],
                ),
            ),
        ],
    );
    let mut state = granted(&workspace);

    // When
    let plain = handle_notification(&mut state, workspace.open("plain.rst", text));
    let drawn = handle_notification(&mut state, workspace.open("drawn.rst", text));

    // Then
    assert_eq!(
        shown_for(&workspace, &plain, "plain.rst"),
        [(
            "uml.diagrams-disabled".to_string(),
            lsp_types::DiagnosticSeverity::ERROR
        )]
    );
    assert_eq!(shown_for(&workspace, &drawn, "drawn.rst"), []);
}

#[test]
fn test_a_broken_reference_is_an_error_where_the_site_sets_strict_links() {
    // Given
    let text = "See :ref:`nowhere`.\n";
    let site = |strict: bool| {
        serde_json::json!({
            "version": 3,
            "site": {
                "label": "//:site",
                "config": {"source": "rinx.toml"},
                "entity_schema": null,
                "strict_links": strict,
            },
            "inventories": [],
            "libraries": [library("//:docs", &["index.rst"], &serde_json::json!({}))],
        })
        .to_string()
    };
    let mut severities = Vec::new();
    for (name, strict) in [("bazel_lenient_links", false), ("bazel_strict_links", true)] {
        let workspace = bazel_workspace(
            name,
            &[
                ("index.rst", text),
                ("site.lsp_manifest.json", &site(strict)),
            ],
        );
        let mut state = granted(&workspace);
        handle_notification(&mut state, workspace.open("index.rst", text));

        // When
        let rendered = render_all(&mut state);
        severities.push(shown_for(&workspace, &rendered, "index.rst"));
    }

    // Then
    assert_eq!(
        severities,
        [
            vec![(
                "link.broken-ref".to_string(),
                lsp_types::DiagnosticSeverity::WARNING
            )],
            vec![(
                "link.broken-ref".to_string(),
                lsp_types::DiagnosticSeverity::ERROR
            )],
        ]
    );
}

/// A heading whose rendered title fits its underline, and whose written one
/// does not.
const RELEASE_HEADING: &str = "Release {{ release }}\n===========\n";
/// A document rendering a template in, above a mistake of its own.
const INCLUDES_HEADER: &str = "{% include \"_templates/header.rst\" %}\n\n.. foo::\n";

/// A section labelled `install` in `setup.rst`.
const SETUP: &str = ".. _install:\n\nInstalling\n==========\n";

/// A Bazel workspace whose one library, `//:docs`, lists `index.rst` and
/// `setup.rst` (labelling `install`) and is rendered as a Jinja template
/// binding `release`, reading the template `_templates/header.rst` — granted
/// its manifest, with `index.rst` holding `text`.
fn templated_workspace(name: &str, text: &str) -> (Workspace, ServerState) {
    templated_workspace_with(name, text, "Fine.\n")
}

/// [`templated_workspace`], with the template holding `header`.
fn templated_workspace_with(name: &str, text: &str, header: &str) -> (Workspace, ServerState) {
    let workspace = bazel_workspace(
        name,
        &[
            ("index.rst", text),
            ("setup.rst", SETUP),
            ("_templates/header.rst", header),
            (
                "site.lsp_manifest.json",
                &manifest(
                    "//:site",
                    vec![library(
                        "//:docs",
                        &["index.rst", "setup.rst"],
                        &serde_json::json!({
                            "jinja": true,
                            "jinja_context": {"release": "0.1"},
                            "parse_data": ["_templates/header.rst"],
                        }),
                    )],
                ),
            ),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));
    (workspace, state)
}

/// Whether hovering `file` at `line` and `character` shows anything.
fn hovers(
    state: &mut ServerState,
    workspace: &Workspace,
    file: &str,
    line: u32,
    character: u32,
) -> bool {
    let request = Request::new(
        RequestId::from(8),
        "textDocument/hover".to_string(),
        serde_json::json!({
            "textDocument": {"uri": workspace.uri(file)},
            "position": {"line": line, "character": character},
        }),
    );
    let response = handle_request(state, request);
    response.response_result.expect("a result") != serde_json::Value::Null
}

#[test]
fn test_a_jinja_library_renders_its_documents_with_its_context() {
    // Given
    let (workspace, mut state) = templated_workspace("bazel_jinja", RELEASE_HEADING);

    // When
    let codes = opened_codes(&mut state, &workspace, "index.rst", RELEASE_HEADING);

    // Then the title is `Release 0.1`, which its underline fits
    assert_eq!(codes, Vec::<String>::new());
}

#[test]
fn test_editing_an_open_template_re_diagnoses_the_document_rendering_it() {
    // Given the document open, and its template open and clean
    let (workspace, mut state) = templated_workspace("bazel_jinja_edit", INCLUDES_HEADER);
    handle_notification(&mut state, workspace.open("index.rst", INCLUDES_HEADER));
    handle_notification(
        &mut state,
        workspace.open("_templates/header.rst", "Fine.\n"),
    );

    // When the template's buffer breaks, unsaved
    let replies = handle_notification(
        &mut state,
        workspace.change("_templates/header.rst", 2, "Fine.\n\n.. bar::\n"),
    );

    // Then the template shows what the document found in it, and the
    // document's own mistake stays on the line it was written on
    assert_eq!(
        workspace.codes_for(&replies, "_templates/header.rst"),
        Some(vec!["directive.unknown".to_string()])
    );
    let published = replies
        .iter()
        .filter_map(|message| match message {
            Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics" =>
            {
                Some(published(message))
            }
            _ => None,
        })
        .find(|params| params.uri == workspace.uri("index.rst"))
        .expect("the document is re-published");
    assert_eq!(
        published
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.range.start.line)
            .collect::<Vec<_>>(),
        [2]
    );
}

#[test]
fn test_a_template_stays_quiet_while_the_document_rendering_it_fails() {
    // Given a template that is wrong only on its own, both open and clean
    let header = "|name|\n";
    let page = ".. |name| replace:: N\n\n{% include \"_templates/header.rst\" %}\n";
    let (workspace, mut state) = templated_workspace_with("bazel_jinja_quiet", page, header);
    handle_notification(&mut state, workspace.open("index.rst", page));
    let mut messages =
        handle_notification(&mut state, workspace.open("_templates/header.rst", header));

    for (version, broken) in (2..).zip([
        format!("{page}{{{{ rel"),
        format!("{page}{{{{ rel }}}}\n"),
        format!("{{{{ rel\n{page}"),
        format!("{{% include name %}}\n{page}"),
        format!("{{% include \"missing.rst\" %}}\n{page}"),
        format!("{{%- if a %}}\n{page}"),
    ]) {
        // When
        let change = workspace.change("index.rst", version, &broken);
        messages.extend(handle_notification(&mut state, change));

        // Then
        let codes = |file| workspace.codes_for(&messages, file);
        assert!(codes("index.rst").is_some_and(|codes| !codes.is_empty()));
        assert_eq!(codes("_templates/header.rst"), Some(Vec::new()), "{broken}");
    }
}

#[test]
fn test_a_template_changed_on_disk_re_diagnoses_the_open_document_rendering_it() {
    // Given
    let (workspace, mut state) = templated_workspace("bazel_jinja_watch", INCLUDES_HEADER);
    handle_notification(&mut state, workspace.open("index.rst", INCLUDES_HEADER));

    // When
    workspace.write("_templates/header.rst", "Fine.\n\n.. bar::\n");
    let replies = handle_notification(
        &mut state,
        workspace.watched(&[("_templates/header.rst", lsp_types::FileChangeType::CHANGED)]),
    );

    // Then
    assert_eq!(
        workspace.codes_for(&replies, "_templates/header.rst"),
        Some(vec!["directive.unknown".to_string()])
    );
}

#[test]
fn test_a_reference_below_a_template_hovers_on_its_written_line() {
    // Given a three-line template above a reference whose label only the
    // rendered text names, and a reference inside the template
    let text = "{% set target = \"install\" %}{% include \"_templates/header.rst\" %}\n\n\
                See :ref:`{{ target }}`.\n";
    let (workspace, mut state) =
        templated_workspace_with("bazel_jinja_hover", text, "One :ref:`install`.\n\nTwo.\n");
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let below = hovers(&mut state, &workspace, "index.rst", 2, 8);
    let on_include = hovers(&mut state, &workspace, "index.rst", 0, 8);

    // Then the reference written below hovers where it was written, and the
    // template's own does not hover on the line that renders it in
    assert!(below);
    assert!(!on_include);
}

/// The labels the open document `file` completes at `line` and `character`.
pub(super) fn completed_labels(
    state: &mut ServerState,
    workspace: &Workspace,
    file: &str,
    at: (u32, u32),
) -> Vec<String> {
    let items = completed_items(state, workspace, file, at);
    items.into_iter().map(|item| item.label).collect()
}

/// The items a completion at `at`, a line and a character, of `file` offers.
pub(super) fn completed_items(
    state: &mut ServerState,
    workspace: &Workspace,
    file: &str,
    at: (u32, u32),
) -> Vec<lsp_types::CompletionItem> {
    completed_list(state, workspace, file, at).items
}

/// As [`completed_items`], with whether the editor has to ask again.
pub(super) fn completed_list(
    state: &mut ServerState,
    workspace: &Workspace,
    file: &str,
    (line, character): (u32, u32),
) -> lsp_types::CompletionList {
    use lsp_types::request::Completion;
    let request = Request::new(
        RequestId::from(9),
        Completion::METHOD.to_string(),
        lsp_types::CompletionParams {
            text_document_position: lsp_types::TextDocumentPositionParams::new(
                TextDocumentIdentifier::new(workspace.uri(file)),
                lsp_types::Position::new(line, character),
            ),
            work_done_progress_params: lsp_types::WorkDoneProgressParams::default(),
            partial_result_params: lsp_types::PartialResultParams::default(),
            context: None,
        },
    );
    let result = handle_request(state, request)
        .response_result
        .expect("a result");
    match serde_json::from_value::<Option<lsp_types::CompletionResponse>>(result)
        .expect("a completion")
    {
        Some(lsp_types::CompletionResponse::List(list)) => list,
        Some(lsp_types::CompletionResponse::Array(items)) => lsp_types::CompletionList {
            is_incomplete: false,
            items,
        },
        None => lsp_types::CompletionList::default(),
    }
}

#[test]
fn test_a_document_completes_the_entity_types_of_its_own_library_only() {
    // Given — the site and one library name the schema, the other library
    // does not, as `docs/features/` has it
    let schema = serde_json::json!({
        "source": "reqs/entities.toml", "path": "reqs/entities.toml",
    });
    let mut site = serde_json::from_str::<serde_json::Value>(&manifest(
        "//:site",
        vec![
            library(
                "//reqs:docs",
                &["reqs/index.rst"],
                &serde_json::json!({ "entity_schema": schema }),
            ),
            library("//other:docs", &["other/index.rst"], &serde_json::json!({})),
        ],
    ))
    .expect("a manifest");
    site["site"]["entity_schema"] = serde_json::json!({"source": "reqs/entities.toml"});
    let workspace = bazel_workspace(
        "bazel_completion_schema",
        &[
            ("reqs/index.rst", ""),
            ("reqs/entities.toml", SCHEMA),
            ("other/index.rst", ""),
            ("site.lsp_manifest.json", &site.to_string()),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));
    handle_notification(&mut state, workspace.open("reqs/index.rst", ".. \n"));
    handle_notification(&mut state, workspace.open("other/index.rst", ".. \n"));

    // When
    let in_reqs = completed_labels(&mut state, &workspace, "reqs/index.rst", (0, 3));
    let in_other = completed_labels(&mut state, &workspace, "other/index.rst", (0, 3));

    // Then
    assert!(in_reqs.iter().any(|label| label == "req"), "{in_reqs:?}");
    assert!(!in_other.iter().any(|label| label == "req"), "{in_other:?}");
    assert!(in_other.iter().any(|label| label == "note"));
}
