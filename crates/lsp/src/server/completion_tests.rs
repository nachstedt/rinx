//! Completing a `:ref:` or `:doc:` target, a directive's name, option or
//! option value, and a role's name: the capability the server announces,
//! and the items a request is answered with from the workspace index, the
//! directive specs and the role table.

use super::test_support::*;
use lsp_types::request::Completion;
use lsp_types::{
    CompletionList, CompletionOptions, CompletionParams, CompletionResponse, Position,
    TextDocumentPositionParams,
};

/// A section labelled `install` in `setup.rst`, and a titled document in a
/// subdirectory that references nothing yet.
const SETUP: &str = ".. _install:\n\nInstalling\n==========\n\nText.\n";
const NOTES: &str = "Notes\n=====\n\nText.\n";

pub(super) fn completion(uri: Uri, line: u32, character: u32) -> Request {
    Request::new(
        RequestId::from(7),
        Completion::METHOD.to_string(),
        CompletionParams {
            text_document_position: TextDocumentPositionParams::new(
                TextDocumentIdentifier::new(uri),
                Position::new(line, character),
            ),
            work_done_progress_params: lsp_types::WorkDoneProgressParams::default(),
            partial_result_params: lsp_types::PartialResultParams::default(),
            context: None,
        },
    )
}

/// [`completion`] asked by the client as `trigger` was typed.
fn completion_triggered_by(uri: Uri, line: u32, character: u32, trigger: &str) -> Request {
    let mut request = completion(uri, line, character);
    request.params["context"] = serde_json::json!({
        "triggerKind": 2,
        "triggerCharacter": trigger,
    });
    request
}

/// The completion list `response` carries, or `None` for a null result.
pub(super) fn list(response: &Response) -> Option<CompletionList> {
    let result = response.response_result.clone().expect("a result");
    let result: Option<CompletionResponse> = serde_json::from_value(result).expect("a completion");
    result.map(|result| match result {
        CompletionResponse::List(list) => list,
        CompletionResponse::Array(items) => CompletionList {
            is_incomplete: false,
            items,
        },
    })
}

/// Each item's label and detail.
fn shown(list: &CompletionList) -> Vec<(String, Option<String>)> {
    list.items
        .iter()
        .map(|item| (item.label.clone(), item.detail.clone()))
        .collect()
}

/// A scanned server over `setup.rst` and `guide/notes.rst`, with `notes`
/// opened at `text`.
pub(super) fn server_with_notes(name: &str, text: &str) -> (Workspace, ServerState) {
    let workspace = Workspace::new(name, &[("setup.rst", SETUP), ("guide/notes.rst", NOTES)]);
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    handle_notification(&mut state, workspace.open("guide/notes.rst", text));
    (workspace, state)
}

#[test]
fn test_initialize_result_announces_completion_on_its_trigger_characters() {
    // When
    let (result, _) = initialize_result(&ClientCapabilities::default());

    // Then
    let Some(CompletionOptions {
        trigger_characters: Some(triggers),
        ..
    }) = result.capabilities.completion_provider
    else {
        panic!("completion announced with trigger characters");
    };
    assert_eq!(triggers, ["`", "<", "/", ".", ":", " ", "{", "(", "#"]);
}

#[test]
fn test_completion_lists_every_label_with_its_title() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_ref", "See :ref:`\n");

    // When
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 0, 10),
    );

    // Then
    let list = list(&response).expect("items");
    assert!(!list.is_incomplete);
    assert_eq!(
        shown(&list),
        [("install".to_string(), Some("Installing".to_string()))]
    );
}

#[test]
fn test_completion_lists_labels_for_the_std_spelling_of_ref() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_std_ref", "See :std:ref:`\n");

    // When
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 0, 14),
    );

    // Then
    let list = list(&response).expect("items");
    assert_eq!(
        shown(&list),
        [("install".to_string(), Some("Installing".to_string()))]
    );
}

#[test]
fn test_completion_names_documents_relative_to_the_current_one() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_doc", "See :doc:`se`\n");

    // When — the cursor after `se`
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 0, 12),
    );

    // Then
    let list = list(&response).expect("items");
    assert_eq!(
        shown(&list),
        [
            ("notes".to_string(), Some("<no title>".to_string())),
            ("../setup".to_string(), Some("Installing".to_string())),
        ]
    );
    let Some(lsp_types::CompletionTextEdit::Edit(edit)) = &list.items[1].text_edit else {
        panic!("a text edit");
    };
    assert_eq!(
        edit.range,
        lsp_types::Range::new(Position::new(0, 10), Position::new(0, 12))
    );
}

#[test]
fn test_completion_sees_a_label_defined_in_an_edited_buffer() {
    // Given — the label exists only in the open buffer, never saved
    let (workspace, mut state) = server_with_notes(
        "complete_buffer",
        ".. _notes-start:\n\nNotes\n=====\n\n:ref:`\n",
    );

    // When
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 5, 6),
    );

    // Then
    let labels: Vec<String> = shown(&list(&response).expect("items"))
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, ["install", "notes-start"]);
}

#[test]
fn test_completion_is_incomplete_while_the_scan_runs() {
    // Given — the scan has not finished
    let workspace = Workspace::new("complete_scanning", &[("setup.rst", SETUP)]);
    let (mut state, _) = workspace.server(false);
    handle_notification(&mut state, workspace.open("notes.rst", ":ref:`\n"));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("notes.rst"), 0, 6));

    // Then
    assert!(list(&response).expect("items").is_incomplete);
}

#[test]
fn test_completion_answers_null_outside_a_role() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_outside", "See :ref:`install`.\n");

    // When
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 0, 19),
    );

    // Then
    assert_eq!(list(&response), None);
}

#[test]
fn test_completion_answers_null_outside_every_workspace_folder() {
    // Given — `uri()` lies in no folder
    let mut state = ServerState::new(PositionEncoding::Utf16);
    handle_notification(&mut state, did_open(":ref:`\n"));

    // When
    let response = handle_request(&mut state, completion(uri(), 0, 6));

    // Then
    assert_eq!(list(&response), None);
}

#[test]
fn test_completion_answers_null_for_a_document_not_open() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_closed", ":ref:`\n");

    // When
    let response = handle_request(&mut state, completion(workspace.uri("setup.rst"), 0, 0));

    // Then
    assert_eq!(list(&response), None);
}

#[test]
fn test_completion_refuses_malformed_parameters() {
    // Given
    let mut state = ServerState::new(PositionEncoding::Utf16);
    let request = Request::new(
        RequestId::from(7),
        Completion::METHOD.to_string(),
        serde_json::json!({ "textDocument": 3 }),
    );

    // When
    let response = handle_request(&mut state, request);

    // Then
    assert_eq!(response.id, RequestId::from(7));
    assert_eq!(
        response.response_result.err().map(|error| error.code),
        Some(ErrorCode::InvalidParams as i32)
    );
}

/// The labels of the items completing the open document `file`, opened in a
/// scanned workspace of `files`, at `line` and `character`.
fn labels_at(
    name: &str,
    files: &[(&str, &str)],
    (file, text): (&str, &str),
    (line, character): (u32, u32),
) -> Vec<String> {
    let (workspace, mut state) = scanned(name, files);
    handle_notification(&mut state, workspace.open(file, text));
    let response = handle_request(&mut state, completion(workspace.uri(file), line, character));
    list(&response)
        .map(|list| list.items.into_iter().map(|item| item.label).collect())
        .unwrap_or_default()
}

#[test]
fn test_completion_lists_directive_names_after_a_marker() {
    // Given / When
    let labels = labels_at(
        "complete_directive",
        &[("index.rst", "")],
        ("index.rst", ".. no\n"),
        (0, 5),
    );

    // Then
    assert!(labels.iter().any(|label| label == "note"));
    assert!(labels.iter().any(|label| label == "py:function"));
}

#[test]
fn test_completion_resolves_bare_object_names_against_the_primary_domain() {
    // Given
    let (workspace, mut state) = scanned(
        "complete_primary_domain",
        &[("conf.py", "primary_domain = 'c'\n"), ("index.rst", "")],
    );
    handle_notification(&mut state, workspace.open("index.rst", ".. \n"));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 0, 3));

    // Then — a bare `function` is C's, and `namespace` is offered bare
    let list = list(&response).expect("items");
    let function = list
        .items
        .iter()
        .find(|item| item.label == "function")
        .expect("a `function` item");
    assert_eq!(function.detail.as_deref(), Some("Describes a C function."));
    assert!(list.items.iter().any(|item| item.label == "namespace"));
}

#[test]
fn test_completion_writes_a_directive_as_a_snippet_for_a_client_taking_one() {
    // Given
    let workspace = Workspace::new("complete_snippet", &[("index.rst", "")]);
    let (state, _) = workspace.server(false);
    let mut state = state.with_completion_format(crate::completion::TextFormat::Snippet);
    state.on_scan_event(workspace.scanned());
    handle_notification(&mut state, workspace.open("index.rst", ".. \n"));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 0, 3));

    // Then
    let list = list(&response).expect("items");
    let note = list
        .items
        .iter()
        .find(|item| item.label == "note")
        .expect("a `note` item");
    assert_eq!(
        note.insert_text_format,
        Some(lsp_types::InsertTextFormat::SNIPPET)
    );
    let Some(lsp_types::CompletionTextEdit::Edit(edit)) = &note.text_edit else {
        panic!("a text edit");
    };
    assert_eq!(edit.new_text, "note::\n\n   $0");
}

#[test]
fn test_completion_lists_the_options_a_directive_takes_and_has_not_written() {
    // Given / When
    let labels = labels_at(
        "complete_option",
        &[("index.rst", "")],
        ("index.rst", ".. toctree::\n   :hidden:\n   :\n"),
        (2, 4),
    );

    // Then
    assert!(labels.iter().any(|label| label == "maxdepth"));
    assert!(!labels.iter().any(|label| label == "hidden"));
}

#[test]
fn test_completion_lists_a_choice_option_s_values() {
    // Given / When
    let labels = labels_at(
        "complete_value",
        &[("index.rst", "")],
        ("index.rst", ".. |logo| image:: a.png\n   :align: \n"),
        (1, 11),
    );

    // Then — a substitution's image aligns to the text around it
    assert_eq!(labels, ["top", "middle", "bottom"]);
}

#[test]
fn test_completion_offers_no_name_for_a_substitution_s_image() {
    // Given / When
    let labels = labels_at(
        "complete_substitution_option",
        &[("index.rst", "")],
        ("index.rst", ".. |logo| image:: a.png\n   :\n"),
        (1, 4),
    );

    // Then — the parser refuses one there
    assert!(labels.iter().any(|label| label == "alt"), "{labels:?}");
    assert!(!labels.iter().any(|label| label == "name"), "{labels:?}");
}

#[test]
fn test_completion_lists_the_fields_of_the_types_an_update_matches() {
    // Given — a requirement type with a status, and a spec type without one
    let conf = "extensions = ['sphinx_needs']\n\
        needs_types = [{'directive': 'req'}, {'directive': 'spec'}]\n\
        needs_extra_options = ['status']\n";
    let reqs = ".. req:: Brakes\n   :id: R_1\n";
    let update = ".. entity-update:: R_1\n   :\n";

    // When
    let labels = labels_at(
        "complete_update",
        &[("conf.py", conf), ("reqs.rst", reqs), ("index.rst", "")],
        ("index.rst", update),
        (1, 4),
    );

    // Then — `:strict:`, then the fields of `req`
    assert_eq!(labels.first().map(String::as_str), Some("strict"));
    assert!(labels.iter().any(|label| label == "status"));
    assert!(!labels.iter().any(|label| label == "id"));
}

#[test]
fn test_completion_answers_null_in_a_directive_s_content() {
    // Given / When
    let (workspace, mut state) = scanned("complete_content", &[("index.rst", "")]);
    let text = ".. note::\n\n   Some text\n";
    handle_notification(&mut state, workspace.open("index.rst", text));
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 2, 7));

    // Then
    assert_eq!(list(&response), None);
}

#[test]
fn test_completion_lists_role_names_after_a_colon() {
    // When
    let labels = labels_at(
        "complete_role_name",
        &[("index.rst", "")],
        ("index.rst", "See :\n"),
        (0, 5),
    );

    // Then — the table's roles, spelled for the default domain `py`
    for name in ["ref", "doc", "py:func", "class", "c:macro", "entity"] {
        assert!(labels.iter().any(|label| label == name), "{name}");
    }
    assert!(!labels.iter().any(|label| label == "macro"));
}

#[test]
fn test_completion_spells_bare_role_names_for_the_primary_domain() {
    // When
    let labels = labels_at(
        "complete_role_name_c",
        &[("index.rst", ""), ("conf.py", "primary_domain = 'c'\n")],
        ("index.rst", "See :\n"),
        (0, 5),
    );

    // Then
    assert!(labels.iter().any(|label| label == "macro"));
    assert!(!labels.iter().any(|label| label == "class"));
}

#[test]
fn test_completion_lists_the_roles_defined_above_the_cursor() {
    // Given — one role defined above the cursor, one below
    let text = ".. role:: python(code)\n\nSee :\n\n.. role:: shell(code)\n";

    // When
    let labels = labels_at(
        "complete_defined_role",
        &[("index.rst", "")],
        ("index.rst", text),
        (2, 5),
    );

    // Then
    assert!(labels.iter().any(|label| label == "python"));
    assert!(!labels.iter().any(|label| label == "shell"));
}

#[test]
fn test_completion_lists_options_not_roles_in_an_option_block() {
    // When
    let labels = labels_at(
        "complete_option_not_role",
        &[("index.rst", "")],
        ("index.rst", ".. image:: a.png\n   :\n"),
        (1, 4),
    );

    // Then
    assert!(labels.iter().any(|label| label == "alt"));
    assert!(!labels.iter().any(|label| label == "ref"));
}

#[test]
fn test_completion_lists_no_roles_after_an_option_s_closing_colon() {
    // Given — the colon closing `:align:` is a trigger character, and the
    // field marker is no role
    let (workspace, mut state) = server_with_notes("complete_closed_option", "");
    let text = ".. image:: a.png\n   :align:\n";
    handle_notification(&mut state, workspace.change("guide/notes.rst", 2, text));

    // When
    let response = handle_request(
        &mut state,
        completion_triggered_by(workspace.uri("guide/notes.rst"), 1, 10, ":"),
    );

    // Then
    assert_eq!(list(&response).map(|list| shown(&list)), None);
}

#[test]
fn test_a_typed_space_completes_an_option_s_value() {
    // Given
    let (workspace, mut state) = server_with_notes("complete_space_value", "");
    let text = ".. |logo| image:: a.png\n   :align: \n";
    handle_notification(&mut state, workspace.change("guide/notes.rst", 2, text));

    // When
    let response = handle_request(
        &mut state,
        completion_triggered_by(workspace.uri("guide/notes.rst"), 1, 11, " "),
    );

    // Then
    let labels: Vec<String> = list(&response)
        .map(|list| shown(&list).into_iter().map(|(label, _)| label).collect())
        .unwrap_or_default();
    assert!(labels.iter().any(|label| label == "middle"), "{labels:?}");
}

#[test]
fn test_a_typed_space_completes_nothing_but_an_option_s_value() {
    // Given — a space typed inside a reference's title, which completes its
    // target when asked
    let (workspace, mut state) = server_with_notes("complete_space_title", "");
    let text = "See :ref:`Installing the \n";
    handle_notification(&mut state, workspace.change("guide/notes.rst", 2, text));
    let uri = workspace.uri("guide/notes.rst");

    // When
    let typed = handle_request(&mut state, completion_triggered_by(uri.clone(), 0, 25, " "));
    let asked = handle_request(&mut state, completion(uri, 0, 25));

    // Then
    assert_eq!(list(&typed).map(|list| shown(&list)), None);
    assert!(list(&asked).is_some_and(|list| !list.items.is_empty()));
}

#[test]
fn test_an_option_with_values_reopens_completion_for_a_client_asking_for_it() {
    // Given — a client passing the `reopenCompletion` option
    let workspace = Workspace::new("complete_reopen", &[("index.rst", "")]);
    let (state, _) = workspace.server(false);
    let mut state = state.with_completion_reopening(true);
    state.on_scan_event(workspace.scanned());
    let text = ".. image:: a.png\n   :\n";
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 1, 4));

    // Then — after `:align: ` its values are offered; after `:alt: ` there
    // is nothing to offer
    let list = list(&response).expect("a list");
    let command_of = |label: &str| {
        list.items
            .iter()
            .find(|item| item.label == label)
            .and_then(|item| item.command.as_ref())
            .map(|command| command.command.clone())
    };
    assert_eq!(
        command_of("align").as_deref(),
        Some("editor.action.triggerSuggest")
    );
    assert_eq!(command_of("alt"), None);
}

#[test]
fn test_an_option_reopens_no_completion_for_a_client_not_asking() {
    // Given / When
    let (workspace, mut state) = server_with_notes("complete_no_reopen", "");
    let text = ".. image:: a.png\n   :\n";
    handle_notification(&mut state, workspace.change("guide/notes.rst", 2, text));
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 1, 4),
    );

    // Then
    let list = list(&response).expect("a list");
    assert!(list.items.iter().all(|item| item.command.is_none()));
}

/// The labels and details of the items completing the open document
/// `index.rst`, opened at `text` in a scanned workspace of `files`, at
/// `line` and `character`.
fn targets_at(
    name: &str,
    files: &[(&str, &str)],
    text: &str,
    (line, character): (u32, u32),
) -> Vec<(String, Option<String>)> {
    let (workspace, mut state) = scanned(name, files);
    handle_notification(&mut state, workspace.open("index.rst", text));
    let response = handle_request(
        &mut state,
        completion(workspace.uri("index.rst"), line, character),
    );
    list(&response).map(|list| shown(&list)).unwrap_or_default()
}

/// Two methods: `pkg.Box.open`, written in `index.rst` itself, and
/// `other.Crate.close`, in `api.rst`.
const API: &str = ".. py:module:: other\n\n.. py:class:: Crate\n\n   .. py:method:: close()\n";
const METHODS: &str =
    ".. py:module:: pkg\n\n.. py:class:: Box\n\n   .. py:method:: open()\n\n   See :py:meth:`\n";

#[test]
fn test_completion_writes_a_method_of_the_current_class_by_its_bare_name() {
    // When — inside class `Box` of module `pkg`
    let shown = targets_at(
        "complete_methods",
        &[("index.rst", ""), ("api.rst", API)],
        METHODS,
        (6, 17),
    );

    // Then — the nearer method first, each titled with its qualified name
    assert_eq!(
        shown,
        [
            ("open".to_string(), Some("pkg.Box.open".to_string())),
            (
                "other.Crate.close".to_string(),
                Some("other.Crate.close".to_string())
            ),
        ]
    );
}

#[test]
fn test_completion_of_a_domain_role_is_incomplete_and_filtered_by_what_is_typed() {
    // Given
    let (workspace, mut state) = scanned(
        "complete_methods_typed",
        &[("index.rst", ""), ("api.rst", API)],
    );
    let text = METHODS.replace(":py:meth:`", ":py:meth:`oth");
    handle_notification(&mut state, workspace.open("index.rst", &text));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 6, 20));

    // Then
    let list = list(&response).expect("items");
    assert!(list.is_incomplete);
    assert_eq!(
        shown(&list),
        [(
            "other.Crate.close".to_string(),
            Some("other.Crate.close".to_string())
        )]
    );
}

#[test]
fn test_completion_names_an_option_of_the_ambient_program_alone() {
    // Given
    let text = ".. program:: tool\n\n.. option:: -v\n\n   Verbose.\n\nSee :option:`\n";

    // When
    let shown = targets_at(
        "complete_option_target",
        &[("index.rst", "")],
        text,
        (6, 13),
    );

    // Then
    assert_eq!(shown, [("-v".to_string(), Some("tool.-v".to_string()))]);
}

#[test]
fn test_completion_lists_glossary_terms_and_equations() {
    // Given
    let glossary = ".. glossary::\n\n   Widget\n      A thing.\n\n.. math::\n   :label: euler\n\n   e^{i\\pi} = -1\n";

    // When
    let terms = targets_at(
        "complete_terms",
        &[("index.rst", ""), ("glossary.rst", glossary)],
        "See :term:`\n",
        (0, 11),
    );
    let equations = targets_at(
        "complete_equations",
        &[("index.rst", ""), ("glossary.rst", glossary)],
        "See :eq:`\n",
        (0, 9),
    );

    // Then
    assert_eq!(
        terms.first().map(|(label, _)| label.as_str()),
        Some("Widget")
    );
    assert_eq!(
        equations.first().map(|(label, _)| label.as_str()),
        Some("euler")
    );
}

#[test]
fn test_completion_reads_a_bare_role_as_the_default_role_in_force() {
    // Given — `py:func` made the default above the cursor
    let api = ".. py:module:: tools\n\n.. py:function:: run()\n";
    let text = ".. default-role:: py:func\n\nCall `\n";

    // When
    let shown = targets_at(
        "complete_default_role",
        &[("index.rst", ""), ("api.rst", api)],
        text,
        (2, 6),
    );

    // Then
    assert_eq!(
        shown,
        [("tools.run".to_string(), Some("tools.run".to_string()))]
    );
}

#[test]
fn test_completion_offers_nothing_for_a_bare_backtick_without_a_default_role() {
    // When / Then
    assert!(
        targets_at(
            "complete_title_reference",
            &[("index.rst", "")],
            "A `\n",
            (0, 3)
        )
        .is_empty()
    );
}

#[test]
fn test_completion_lists_an_inventory_s_entries_for_a_role_naming_it() {
    // Given — a project whose `conf.py` reads Python's inventory from a file
    let conf = "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = {'python': ('https://docs.python.org/3/', '_inv/python.inv')}\n";
    let workspace = Workspace::new(
        "complete_inventory",
        &[("conf.py", conf), ("index.rst", "")],
    );
    write_python_inventory(
        &workspace.root.join("_inv/python.inv"),
        &[("dict", "py:class", "library/stdtypes.html#$")],
    );
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    let text = "See :external+python:py:class:`\n";
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 0, 31));

    // Then
    let list = list(&response).expect("items");
    assert_eq!(
        shown(&list),
        [("dict".to_string(), Some("dict".to_string()))]
    );
    assert_eq!(
        list.items[0]
            .label_details
            .as_ref()
            .and_then(|d| d.description.as_deref()),
        Some("(in Python v3.14)")
    );
}

#[test]
fn test_completion_writes_the_prefix_where_the_type_needs_one() {
    // Given — labels need a prefix, classes none
    let conf = "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = {'python': ('https://docs.python.org/3/', '_inv/python.inv')}\nintersphinx_disabled_reftypes = ['std:label']\n";
    let workspace = Workspace::new("complete_prefix", &[("conf.py", conf), ("index.rst", "")]);
    write_python_inventory(
        &workspace.root.join("_inv/python.inv"),
        &[
            ("dict", "py:class", "library/stdtypes.html#$"),
            ("dining", "std:label", "dining.html#$"),
        ],
    );
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    let text = ":py:class:`di\n\n:ref:`di\n\n:any:`di\n";
    handle_notification(&mut state, workspace.open("index.rst", text));
    let mut written = |line: u32, character: u32| {
        let request = completion(workspace.uri("index.rst"), line, character);
        let response = handle_request(&mut state, request);
        let items = list(&response).expect("items").items;
        let text_of = |item: lsp_types::CompletionItem| (item.label, item.filter_text);
        items.into_iter().map(text_of).collect::<Vec<_>>()
    };

    // When / Then — what is typed still finds the prefixed one
    let (class, label) = (written(0, 13), written(2, 8));
    assert_eq!(class, [("dict".to_string(), None)]);
    assert_eq!(
        label,
        [("python:dining".to_string(), Some("dining".to_string()))]
    );
    assert_eq!(written(4, 8), [class, label].concat());
}

#[test]
fn test_a_markdown_link_finds_what_sphinx_disables_for_roles() {
    // Given — as MyST-Parser looks links up without intersphinx's setting
    let conf = "extensions = ['myst_parser', 'sphinx.ext.intersphinx']\nintersphinx_mapping = {'python': ('https://docs.python.org/3/', '_inv/python.inv')}\nintersphinx_disabled_reftypes = ['*']\n";
    let workspace = Workspace::new("link_disabled", &[("conf.py", conf), ("index.md", "")]);
    write_python_inventory(
        &workspace.root.join("_inv/python.inv"),
        &[
            ("dining", "std:label", "dining.html#$"),
            ("distutils/index", "std:doc", "distutils/index.html"),
        ],
    );
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    let text =
        "[](#dining) [](#distutils/index)\n\n{any}`dining` {any}`distutils/index`\n\n{any}`di\n";

    // When
    handle_notification(&mut state, workspace.open("index.md", text));
    let replies = render_all(&mut state);
    let request = completion(workspace.uri("index.md"), 4, 8);
    let response = handle_request(&mut state, request);
    let items = list(&response).expect("items").items;
    let offered: Vec<String> = items.into_iter().map(|item| item.label).collect();

    // Then — the roles alone are broken, and need a prefix
    let broken: Vec<(u32, String)> = replies
        .iter()
        .filter(|reply| matches!(reply, Message::Notification(_)))
        .flat_map(|reply| published(reply).diagnostics)
        .filter(|diagnostic| diagnostic.message.contains("inventory 'python'"))
        .map(|diagnostic| (diagnostic.range.start.line, diagnostic.message))
        .collect();
    let lines: Vec<u32> = broken.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [2, 2], "{broken:?}");
    assert!(
        broken[0].1.contains("intersphinx_disabled_reftypes"),
        "{broken:?}"
    );
    assert_eq!(offered, ["python:dining", "python:distutils/index"]);
}

#[test]
fn test_completion_names_the_fragment_a_label_was_written_in() {
    // Given — `guide.rst` defines `own` and includes `setup` from a fragment
    let workspace = Workspace::new(
        "complete_fragment_label",
        &[
            (
                "guide.rst",
                "Guide\n=====\n\n.. _own:\n\nText.\n\n.. include:: shared/setup.inc\n",
            ),
            ("shared/setup.inc", ".. _setup:\n\nSetting up\n----------\n"),
            ("index.rst", ""),
        ],
    );
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    handle_notification(&mut state, workspace.open("index.rst", "See :ref:`\n"));

    // When
    let response = handle_request(&mut state, completion(workspace.uri("index.rst"), 0, 10));

    // Then — each label names the file it was written in
    let list = list(&response).expect("items");
    let described: Vec<(&str, Option<&str>)> = list
        .items
        .iter()
        .map(|item| {
            (
                item.label.as_str(),
                item.label_details
                    .as_ref()
                    .and_then(|details| details.description.as_deref()),
            )
        })
        .collect();
    assert_eq!(
        described,
        [
            ("own", Some("guide.rst")),
            ("setup", Some("shared/setup.inc"))
        ]
    );
}

#[test]
fn test_completion_reads_names_in_any_letter_case() {
    // Given — a directive, its option and a role, none in lower case
    let options = labels_at(
        "complete_option_any_case",
        &[("index.rst", "")],
        ("index.rst", ".. Image:: a.png\n   :Alt: A\n   :\n"),
        (2, 4),
    );
    let values = labels_at(
        "complete_value_any_case",
        &[("index.rst", "")],
        ("index.rst", ".. |logo| Image:: a.png\n   :Align: \n"),
        (1, 11),
    );
    let documents = labels_at(
        "complete_target_any_case",
        &[("index.rst", ""), ("guide.rst", "Guide\n=====\n")],
        ("index.rst", "See :Doc:`g\n"),
        (0, 11),
    );

    // Then — `:alt:` is written already
    assert!(options.iter().any(|label| label == "align"), "{options:?}");
    assert!(!options.iter().any(|label| label == "alt"), "{options:?}");
    assert!(values.iter().any(|label| label == "top"), "{values:?}");
    assert!(
        documents.iter().any(|label| label.contains("guide")),
        "{documents:?}"
    );
}

#[test]
fn test_completion_lists_an_inline_target_as_a_label() {
    // Given
    let text = "An _`inline spot`.\n\nSee :ref:`x`.\n";
    let (workspace, mut state) = server_with_notes("completion_inline_target", text);

    // When — right after the role's opening backquote
    let response = handle_request(
        &mut state,
        completion(workspace.uri("guide/notes.rst"), 2, 10),
    );

    // Then
    let labels: Vec<String> = shown(&list(&response).expect("a list"))
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert!(labels.contains(&"inline spot".to_string()), "{labels:?}");
}
