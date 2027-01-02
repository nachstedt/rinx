//! Renaming a label, an entity id or an equation label: the capability the
//! server announces, the name `prepareRename` finds, the edit a rename
//! answers with across the project's files, and every refusal.

use std::collections::BTreeMap;

use super::test_support::*;
use lsp_types::{
    DocumentChanges, OneOf, Position, PrepareRenameResponse, Range, RenameClientCapabilities,
    TextDocumentClientCapabilities, TextEdit, WorkspaceEdit,
};

/// A section labelled `install` in `setup.rst`, on its fourth line.
const SETUP: &str = "Setup\n=====\n\n.. _install:\n\nInstalling\n==========\n\nText.\n";

/// Two uses of `install` in a document no editor holds open, one titled.
const GUIDE: &str =
    "Guide\n=====\n\nFirst :ref:`install`.\n\nThen :ref:`the steps <install>` again.\n";

/// A scanned server over `files`, with `notes.rst` written and opened at
/// `text`.
fn server_over(name: &str, files: &[(&str, &str)], text: &str) -> (Workspace, ServerState) {
    let mut files = files.to_vec();
    files.push(("notes.rst", text));
    let (workspace, mut state) = scanned(name, &files);
    handle_notification(&mut state, workspace.open("notes.rst", text));
    (workspace, state)
}

/// The document edits of `changes`, which a client reads back as plain
/// edits when every operation is one.
fn document_edits(changes: DocumentChanges) -> Vec<lsp_types::TextDocumentEdit> {
    match changes {
        DocumentChanges::Edits(edits) => edits,
        DocumentChanges::Operations(operations) => operations
            .into_iter()
            .map(|operation| match operation {
                lsp_types::DocumentChangeOperation::Edit(edit) => edit,
                lsp_types::DocumentChangeOperation::Op(_) => panic!("no file operation"),
            })
            .collect(),
    }
}

/// The name of the file `uri` names.
fn file_name(uri: &lsp_types::Uri) -> String {
    uri.path()
        .as_str()
        .rsplit('/')
        .next()
        .expect("a name")
        .to_string()
}

/// Every edit of `edit`, by the name of the file it changes.
fn edits_by_file(edit: WorkspaceEdit) -> BTreeMap<String, Vec<TextEdit>> {
    let by_uri: Vec<(lsp_types::Uri, Vec<TextEdit>)> = match edit.document_changes {
        Some(changes) => document_edits(changes)
            .into_iter()
            .map(|edit| {
                let edits = edit
                    .edits
                    .into_iter()
                    .map(|edit| match edit {
                        OneOf::Left(edit) => edit,
                        OneOf::Right(annotated) => annotated.text_edit,
                    })
                    .collect();
                (edit.text_document.uri, edits)
            })
            .collect(),
        None => edit.changes.expect("changes").into_iter().collect(),
    };
    by_uri
        .into_iter()
        .map(|(uri, edits)| (file_name(&uri), edits))
        .collect()
}

/// Each file `edit` changes, by name, as its text on disk reads with the edit
/// applied. Every test text is ASCII, so a protocol column is a character.
pub(super) fn applied(workspace: &Workspace, edit: WorkspaceEdit) -> BTreeMap<String, String> {
    edits_by_file(edit)
        .into_iter()
        .map(|(name, mut edits)| {
            let text = std::fs::read_to_string(workspace.root.join(&name)).expect("the file");
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            edits.sort_by_key(|edit| {
                std::cmp::Reverse((edit.range.start.line, edit.range.start.character))
            });
            for edit in edits {
                let (first, last) = (edit.range.start.line, edit.range.end.line);
                let kept_before = &lines[first as usize][..edit.range.start.character as usize];
                let kept_after = &lines[last as usize][edit.range.end.character as usize..];
                let line = format!("{kept_before}{}{kept_after}", edit.new_text);
                lines.splice(first as usize..=last as usize, [line]);
            }
            (name, lines.join("\n") + "\n")
        })
        .collect()
}

/// The texts renaming at `line`/`character` of `notes.rst` to `new_name`
/// leaves, by file.
fn renamed(
    workspace: &Workspace,
    state: &mut ServerState,
    line: u32,
    character: u32,
    new_name: &str,
) -> BTreeMap<String, String> {
    renamed_in(workspace, state, "notes.rst", (line, character), new_name)
}

/// The texts renaming at `at` (line, character) of `file` to `new_name`
/// leaves, by file.
fn renamed_in(
    workspace: &Workspace,
    state: &mut ServerState,
    file: &str,
    at: (u32, u32),
    new_name: &str,
) -> BTreeMap<String, String> {
    let edit = rename_at(state, workspace.uri(file), at.0, at.1, new_name)
        .expect("a rename")
        .expect("an edit");
    applied(workspace, edit)
}

fn texts(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, text)| ((*name).to_string(), (*text).to_string()))
        .collect()
}

#[test]
fn test_initialize_result_announces_rename_with_prepare_when_the_client_prepares() {
    // Given
    let preparing = ClientCapabilities {
        text_document: Some(TextDocumentClientCapabilities {
            rename: Some(RenameClientCapabilities {
                prepare_support: Some(true),
                ..RenameClientCapabilities::default()
            }),
            ..TextDocumentClientCapabilities::default()
        }),
        ..ClientCapabilities::default()
    };

    // When
    let (plain, _) = initialize_result(&ClientCapabilities::default());
    let (prepared, _) = initialize_result(&preparing);

    // Then
    assert_eq!(plain.capabilities.rename_provider, Some(OneOf::Left(true)));
    assert!(matches!(
        prepared.capabilities.rename_provider,
        Some(OneOf::Right(lsp_types::RenameOptions {
            prepare_provider: Some(true),
            ..
        }))
    ));
}

#[test]
fn test_rename_of_a_label_rewrites_its_definition_and_every_use() {
    // Given
    let (workspace, mut state) = server_over(
        "rename_label",
        &[("setup.rst", SETUP), ("guide.rst", GUIDE)],
        "See :ref:`install` now.\n",
    );

    // When — the cursor inside the role
    let after = renamed(&workspace, &mut state, 0, 8, "setup-guide");

    // Then — the target alone in each, titles kept
    assert_eq!(
        after,
        texts(&[
            (
                "guide.rst",
                "Guide\n=====\n\nFirst :ref:`setup-guide`.\n\n\
                 Then :ref:`the steps <setup-guide>` again.\n"
            ),
            ("notes.rst", "See :ref:`setup-guide` now.\n"),
            (
                "setup.rst",
                "Setup\n=====\n\n.. _setup-guide:\n\nInstalling\n==========\n\nText.\n"
            ),
        ])
    );
}

#[test]
fn test_rename_rewrites_the_uses_in_titles_and_captions() {
    // Given
    let text = ".. admonition:: Read :ref:`install`\n\n   Body.\n\n\
                .. list-table:: After install_\n\n   * - :ref:`install`\n\n\
                .. code-block:: sh\n   :caption: From :ref:`install`\n\n   make\n\n\
                .. dropdown:: See\n   :ref:`install`\n\n   Body.\n\n\
                .. uml::\n   :caption: As in\n      :ref:`install`\n\n   A -> B\n\n\
                .. _install:\n\nText.\n";
    let (workspace, mut state) = server_over("rename_titles", &[], text);

    // When — the cursor inside the admonition's title
    let after = renamed(&workspace, &mut state, 0, 24, "setup");

    // Then
    assert_eq!(
        after,
        texts(&[("notes.rst", &text.replace("install", "setup"))])
    );
}

#[test]
fn test_rename_rewrites_named_references_and_leaves_one_through_an_alias() {
    // Given — `docs_` reaches the label through `.. _docs: install_`
    let text = ".. _install:\n\nSee install_, `Install`_ and `the guide <install_>`_.\n\n\
                .. _docs: install_\n\nAnd docs_.\n";
    let (workspace, mut state) = server_over("rename_named", &[], text);

    // When — on the label's name
    let after = renamed(&workspace, &mut state, 0, 6, "setup guide");

    // Then — a bare reference gains backquotes for a name with a blank
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. _setup guide:\n\nSee `setup guide`_, `setup guide`_ and \
             `the guide <setup guide_>`_.\n\n.. _docs: `setup guide`_\n\nAnd docs_.\n"
        )])
    );
}

#[test]
fn test_rename_leaves_roles_and_references_through_a_chained_alias() {
    // Given — `up` and `docs` both stand for the label
    let text = ".. _install:\n\nSee up_, :ref:`docs`, :ref:`T <up>` and :ref:`T <install>`.\n\n\
                .. _up:\n.. _docs: install_\n";
    let (workspace, mut state) = server_over("rename_chained", &[], text);

    // When — on the label's name
    let after = renamed(&workspace, &mut state, 0, 6, "setup");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. _setup:\n\nSee up_, :ref:`docs`, :ref:`T <up>` and :ref:`T <setup>`.\n\n\
             .. _up:\n.. _docs: setup_\n"
        )])
    );
}

#[test]
fn test_rename_rewrites_a_name_and_an_alias_wrapped_over_lines() {
    // Given — the label's name, the alias's destination and, below its name,
    // another alias's wrap onto indented lines
    let text = ".. _a long\n   name:\n\nSee `a long name`_.\n\n\
                .. _docs: `a long\n   name`_\n\n.. _more\n   docs:\n   `a long name`_\n";
    let (workspace, mut state) = server_over("rename_wrapped", &[], text);

    // When — on the second line of the label's name
    let after = renamed(&workspace, &mut state, 1, 4, "install");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. _install:\n\nSee `install`_.\n\n\
             .. _docs: `install`_\n\n.. _more\n   docs:\n   `install`_\n"
        )])
    );
}

#[test]
fn test_rename_rewrites_targets_after_several_spaces() {
    // Given
    let text = "..  _install:\n\nText.\n\n..   _docs: install_\n\nAnd docs_.\n";
    let (workspace, mut state) = server_over("rename_spaced", &[], text);

    // When — on the label's name
    let after = renamed(&workspace, &mut state, 0, 6, "setup");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            "..  _setup:\n\nText.\n\n..   _docs: setup_\n\nAnd docs_.\n"
        )])
    );
}

#[test]
fn test_rename_rewrites_the_alias_of_an_anonymous_target() {
    // Given — both forms, bare
    let text = ".. _install:\n\nSee `one`__ and two__.\n\n.. __: install_\n\n__ install_\n";
    let (workspace, mut state) = server_over("rename_anonymous", &[], text);

    // When — on the label's name
    let after = renamed(&workspace, &mut state, 0, 6, "setup guide");

    // Then — the references write no name to change
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. _setup guide:\n\nSee `one`__ and two__.\n\n\
             .. __: `setup guide`_\n\n__ `setup guide`_\n"
        )])
    );
}

#[test]
fn test_rename_rewrites_quoted_wrapped_and_embedded_anonymous_aliases() {
    // Given — destinations in backquotes, wrapped inside or before the name,
    // and an anonymous reference embedding its own
    let text = ".. _a long name:\n\nSee `one`__, `two`__, `three`__ and `four <a long\nname_>`__.\n\n\
                .. __: `A long name`_\n\n..  __: `a long\n   name`_\n\n__\n   `a long name`_\n";
    let (workspace, mut state) = server_over("rename_anonymous_wrapped", &[], text);

    // When — on the label's name
    let after = renamed(&workspace, &mut state, 0, 6, "install");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. _install:\n\nSee `one`__, `two`__, `three`__ and `four <install_>`__.\n\n\
             .. __: `install`_\n\n..  __: `install`_\n\n__\n   `install`_\n"
        )])
    );
}

#[test]
fn test_rename_of_an_equation_rewrites_its_label_and_its_references() {
    // Given
    let text = ".. math::\n   :label: euler\n\n   e^{i\\pi} = -1\n\nBy :eq:`euler`.\n";
    let (workspace, mut state) = server_over("rename_equation", &[], text);

    // When — on `:label: euler`
    let after = renamed(&workspace, &mut state, 1, 12, "identity");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. math::\n   :label: identity\n\n   e^{i\\pi} = -1\n\nBy :eq:`identity`.\n"
        )])
    );
}

#[test]
fn test_rename_of_an_equation_s_name_rewrites_every_role_wherever_it_starts() {
    // Given — `:name:`, by which both `eq` and `ref` find the equation
    let text = |name: &str| {
        format!(
            ".. math::\n   :name: {name}\n\n   a\n\n\
             :eq:`{name}`, :ref:`it <{name}>`, :any:`{name}` and `{name}`_.\n"
        )
    };
    let (workspace, mut state) = server_over("rename_equation_name", &[], &text("euler"));

    // When / Then — on the option, the `eq` role and the `ref` role
    for (line, character) in [(1, 12), (5, 7), (5, 22)] {
        let after = renamed(&workspace, &mut state, line, character, "identity");
        assert_eq!(after, texts(&[("notes.rst", &text("identity"))]));
    }
}

#[test]
fn test_rename_of_an_equation_s_name_refuses_the_label_of_another() {
    // Given
    let text = ".. math::\n   :name: one\n\n   a\n\n.. math::\n   :label: two\n\n   b\n";
    let (workspace, mut state) = server_over("rename_equation_taken", &[], text);

    // When
    let refused = rename_at(&mut state, workspace.uri("notes.rst"), 1, 12, "two");

    // Then
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn test_rename_of_a_directive_s_name_rewrites_the_option_value() {
    // Given — a toctree, which has no span of its own, named `tree`
    let text = ".. toctree::\n   :name: tree\n\nSee :ref:`the tree <tree>`.\n";
    let (workspace, mut state) = server_over("rename_option", &[], text);

    // When — on the reference
    let after = renamed(&workspace, &mut state, 3, 8, "contents");

    // Then
    assert_eq!(
        after,
        texts(&[(
            "notes.rst",
            ".. toctree::\n   :name: contents\n\nSee :ref:`the tree <contents>`.\n"
        )])
    );
}

#[test]
fn test_prepare_rename_is_the_name_under_the_cursor_with_its_spelling() {
    // Given
    let (workspace, mut state) = server_over(
        "rename_prepare",
        &[("setup.rst", SETUP)],
        "See :ref:`Steps <Install>` now.\n",
    );

    // When — on the role's title
    let prepared = prepare_rename_at(&mut state, workspace.uri("notes.rst"), 0, 12);

    // Then — the target, as written
    assert_eq!(
        prepared,
        Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
            range: Range::new(Position::new(0, 17), Position::new(0, 24)),
            placeholder: "Install".to_string(),
        }))
    );
}

#[test]
fn test_prepare_rename_is_null_where_nothing_is_named() {
    // Given
    let (workspace, mut state) =
        server_over("rename_nothing", &[("setup.rst", SETUP)], "Plain text.\n");

    // When / Then
    assert_eq!(
        prepare_rename_at(&mut state, workspace.uri("notes.rst"), 0, 3),
        Ok(None)
    );
}

#[test]
fn test_rename_versions_each_open_document_when_the_client_takes_document_changes() {
    // Given
    let workspace = Workspace::new(
        "rename_versions",
        &[("setup.rst", SETUP), ("notes.rst", "See :ref:`install`.\n")],
    );
    let (state, _) = workspace.server(false);
    let mut state = state.with_edit_shape(super::renames::EditShape::Versioned);
    state.on_scan_event(workspace.scanned());
    handle_notification(
        &mut state,
        workspace.open("notes.rst", "See :ref:`install`.\n"),
    );

    // When
    let edit = rename_at(&mut state, workspace.uri("notes.rst"), 0, 8, "setup")
        .expect("a rename")
        .expect("an edit");

    // Then — the open document at its version, the closed one at none
    let changes = edit.document_changes.expect("document changes");
    let versions: Vec<(String, Option<i32>)> = document_edits(changes)
        .into_iter()
        .map(|edit| {
            (
                file_name(&edit.text_document.uri),
                edit.text_document.version,
            )
        })
        .collect();
    assert_eq!(
        versions,
        vec![
            ("notes.rst".to_string(), Some(1)),
            ("setup.rst".to_string(), None)
        ]
    );
}

#[test]
fn test_rename_refuses_a_document_a_term_and_a_section() {
    // Given
    let text = "Notes\n=====\n\n:doc:`setup` and :term:`API`.\n\n.. glossary::\n\n   API\n      A contract.\n";
    let (workspace, mut state) = server_over("rename_kinds", &[("setup.rst", SETUP)], text);
    let notes = workspace.uri("notes.rst");

    // When / Then
    assert_eq!(
        rename_at(&mut state, notes.clone(), 3, 8, "x").map(|_| ()),
        Err("a document is renamed by renaming its file".to_string())
    );
    assert_eq!(
        rename_at(&mut state, notes.clone(), 3, 27, "x").map(|_| ()),
        Err("a glossary term is its own text; edit the glossary".to_string())
    );
    assert_eq!(
        prepare_rename_at(&mut state, notes, 0, 2).map(|_| ()),
        Err("a section is named by its title; give it a label to rename that".to_string())
    );
}

#[test]
fn test_rename_refuses_a_name_already_defined_or_unwritable() {
    // Given — `setup` is a label too
    let text = ".. _install:\n\n.. _setup:\n\nSee :ref:`install`.\n";
    let (workspace, mut state) = server_over("rename_taken", &[], text);
    let notes = workspace.uri("notes.rst");

    // When / Then
    assert_eq!(
        rename_at(&mut state, notes.clone(), 4, 12, "Setup").map(|_| ()),
        Err("'Setup' is already defined in this project".to_string())
    );
    assert_eq!(
        rename_at(&mut state, notes.clone(), 4, 12, "a`b").map(|_| ()),
        Err("'a`b': a label cannot hold a backquote, an angle bracket or a backslash".to_string())
    );
    // Its own name, cased differently, is no other definition.
    assert!(rename_at(&mut state, notes, 4, 12, "INSTALL").is_ok());
}

#[test]
fn test_rename_refuses_a_label_two_documents_define() {
    // Given
    let (workspace, mut state) = server_over(
        "rename_ambiguous",
        &[
            ("setup.rst", SETUP),
            ("again.rst", ".. _install:\n\nAgain.\n"),
        ],
        ".. _local:\n\nText.\n",
    );
    handle_notification(&mut state, workspace.open("setup.rst", SETUP));

    // When — on `.. _install:` in setup.rst
    let refused = rename_at(&mut state, workspace.uri("setup.rst"), 3, 6, "x");

    // Then
    assert_eq!(
        refused.map(|_| ()),
        Err("'install' is defined more than once in this project, so it names nothing".to_string())
    );
}

#[test]
fn test_rename_refuses_when_a_closed_file_no_longer_reads_as_its_analysis() {
    // Given — guide.rst changed on disk after the scan, unseen
    let (workspace, mut state) = server_over(
        "rename_stale",
        &[("setup.rst", SETUP), ("guide.rst", GUIDE)],
        "See :ref:`install` now.\n",
    );
    workspace.write("guide.rst", &GUIDE.replace("First :ref:", "At first :ref:"));

    // When
    let refused = rename_at(&mut state, workspace.uri("notes.rst"), 0, 8, "setup");

    // Then — nothing is offered
    let guide = workspace.root.join("guide.rst");
    assert_eq!(
        refused.map(|_| ()),
        Err(format!(
            "line 4 of {} no longer reads as 'install'; save it and try again",
            guide.display()
        ))
    );
}

/// Uses of `R_1` in `index.rst`: its role, a `:ref:` to its label, a
/// relation listing it second, and an update of it.
const ENTITY_USES: &str = "See :need:`R_1` and :ref:`r_1`.\n\n\
.. spec:: Discs\n   :id: S_2\n   :implements: S_1, R_1\n\n\
.. entity-update:: R_1\n   :priority: low\n";

#[test]
fn test_rename_of_an_entity_rewrites_its_id_wherever_it_is_written() {
    // Given
    let (workspace, mut state) = project_with("rename_entity", ENTITY_USES);

    // When — on the need role
    let after = renamed_in(&workspace, &mut state, "index.rst", (0, 12), "R_9");

    // Then — the label a `:ref:` writes takes the new id too
    assert_eq!(
        after,
        texts(&[
            (
                "index.rst",
                "See :need:`R_9` and :ref:`R_9`.\n\n.. spec:: Discs\n   :id: S_2\n   \
                 :implements: S_1, R_9\n\n.. entity-update:: R_9\n   :priority: low\n"
            ),
            (
                "reqs.rst",
                &REQS
                    .replace(":id: R_1", ":id: R_9")
                    .replace(":implements: R_1", ":implements: R_9")
            ),
        ])
    );
}

#[test]
fn test_rename_refuses_an_entity_id_taken_or_never_written() {
    // Given — an entity whose id is generated
    let text = ".. req:: Unnamed\n\nSee :need:`R_1`.\n";
    let (workspace, mut state) = project_with("rename_entity_refused", text);
    let index = workspace.uri("index.rst");

    // When
    let taken = rename_at(&mut state, index.clone(), 2, 12, "S_1");
    let generated = rename_at(&mut state, index, 0, 4, "R_2");

    // Then
    assert_eq!(
        taken.map(|_| ()),
        Err("'S_1' is already defined in this project".to_string())
    );
    let refusal = generated.expect_err("a refusal");
    assert!(
        refusal.ends_with(
            "is composed, generated or imported; write it as the entity's `:id:` to rename it"
        ),
        "{refusal}"
    );
}

#[test]
fn test_rename_refuses_a_label_conf_py_s_prolog_uses() {
    // Given — every document starts with the prolog's reference
    let conf = "rst_prolog = 'Also :ref:`install`.'\n";
    let (workspace, mut state) = server_over(
        "rename_prolog",
        &[("conf.py", conf), ("setup.rst", SETUP)],
        "See :ref:`install` now.\n",
    );

    // When
    let refused = rename_at(&mut state, workspace.uri("notes.rst"), 0, 8, "setup");

    // Then
    assert_eq!(
        refused.map(|_| ()),
        Err(
            "'install' is used in the rst_prolog or rst_epilog, which a rename does not \
             edit"
                .to_string()
        )
    );
}

#[test]
fn test_rename_rewrites_exactly_the_names_behind_tabs() {
    // Given a definition and two uses, each behind a tab
    let notes =
        "..\t_install:\n\nInstalling\n==========\n\n-\tSee\t:ref:`install`.\n\n\tOr install_ it.\n";
    let (workspace, mut state) = server_over("rename_tabs", &[], notes);

    // When — from the use on the sixth line
    let texts_after = renamed(&workspace, &mut state, 5, 13, "setup");

    // Then
    assert_eq!(
        texts_after,
        texts(&[("notes.rst", &notes.replace("install", "setup"))])
    );
}

#[test]
fn test_rename_rewrites_an_inline_target_and_its_uses() {
    // Given
    let text = "An _`inline\nspot` here, see `inline spot`_ and :ref:`it <inline spot>`.\n";
    let (workspace, mut state) = server_over("rename_inline_target", &[], text);

    // When — on the target's own name, then on the second reference to it
    for (line, character) in [(0, 6), (1, 50)] {
        let after = renamed(&workspace, &mut state, line, character, "setup");

        // Then
        assert_eq!(
            after,
            texts(&[(
                "notes.rst",
                "An _`setup` here, see `setup`_ and :ref:`it <setup>`.\n"
            )])
        );
    }
}

#[test]
fn test_rename_refuses_at_a_use_of_an_alias() {
    // Given — `docs` and `up` stand for the label, `emb` through the text of
    // an embedded reference, and a table the label names holds one in its title
    let text = ".. table:: By :ref:`docs`\n   :name: install\n\n   == ==\n   a  b\n   == ==\n\n\
                :ref:`docs` :any:`docs` :ref:`T <up>` :ref:`emb` :ref:`install`\n\n\
                .. _up:\n.. _docs: install_\n\n`emb <install_>`_\n";
    let (workspace, mut state) = server_over("rename_at_alias", &[], text);
    let notes = workspace.uri("notes.rst");
    let refusal = "this leads to 'install' through an alias, which cannot be renamed; \
                   rename 'install' where it is written"
        .to_string();

    // When — on each use of an alias
    for (line, character) in [(0, 20), (7, 7), (7, 18), (7, 33), (7, 44)] {
        let prepared = prepare_rename_at(&mut state, notes.clone(), line, character);
        let renamed = rename_at(&mut state, notes.clone(), line, character, "setup");

        // Then — the label, which is not under the cursor, is left alone
        assert_eq!(prepared, Err(refusal.clone()), "{line}:{character}");
        assert_eq!(renamed, Err(refusal.clone()), "{line}:{character}");
    }
    // The label's own use beside them still renames it.
    assert!(matches!(
        rename_at(&mut state, notes, 7, 56, "setup"),
        Ok(Some(_))
    ));
}

#[test]
fn test_rename_refuses_at_a_use_of_an_entity_s_alias() {
    // Given
    let text = "See :ref:`brakes`.\n\n.. _brakes: R_2_\n\n.. req:: Discs\n   :id: R_2\n";
    let (workspace, mut state) = project_with("rename_at_entity_alias", text);
    let index = workspace.uri("index.rst");

    // When
    let prepared = prepare_rename_at(&mut state, index.clone(), 0, 12);
    let renamed = rename_at(&mut state, index, 0, 12, "R_9");

    // Then
    let refusal = "this leads to 'R_2' through an alias, which cannot be renamed; \
                   rename 'R_2' where it is written";
    assert_eq!(prepared, Err(refusal.to_string()));
    assert_eq!(renamed, Err(refusal.to_string()));
}

#[test]
fn test_prepare_rename_finds_a_name_written_in_an_option() {
    // Given — options below the line their directive's definition spans
    let text = ".. code-block:: sh\n   :name: build\n\n   make\n\n\
                .. math::\n   :label: euler\n\n   x\n\n.. req:: Discs\n   :id: R_2\n";
    let (workspace, mut state) = project_with("rename_prepare_option", text);

    for (line, start, name) in [(1, 10, "build"), (6, 11, "euler"), (11, 8, "R_2")] {
        // When — on the value
        let prepared = prepare_rename_at(&mut state, workspace.uri("index.rst"), line, start + 1);

        // Then
        let end = start + u32::try_from(name.len()).expect("a short name");
        assert_eq!(
            prepared,
            Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
                range: Range::new(Position::new(line, start), Position::new(line, end)),
                placeholder: name.to_string(),
            }))
        );
    }
}

/// Every kind of name, and every way of reaching one.
const EVERY_NAME: &str = "Notes\n=====\n\n.. _my label:\n\nSec\n---\n\n\
.. _alias: `my label`_\n\n.. _up:\n.. _down: alias_\n\n.. _to sec: Sec_\n\n.. __: `my label`_\n\n\
A :ref:`alias` :any:`alias` :ref:`T <my label>` alias_ `x`__ `y <alias_>`_ |sub| Sec_.\n\n\
:ref:`up` :any:`my label` :ref:`to sec` `emb <my label_>`_ :ref:`emb` :doc:`reqs` :ref:`r_1`\n\n\
.. |sub| replace:: see :ref:`alias` or :ref:`my label`\n\n\
.. code-block:: py\n   :caption: C\n   :name: code\n\n   x\n\n:ref:`code` :eq:`eq` :term:`API`\n\n\
.. math::\n   :label: eq\n\n   x\n\n.. toctree::\n   :name: tree\n\n   reqs\n\n\
.. py:function:: f()\n\nBy :py:func:`f` and _`a spot`.\n\n.. glossary::\n\n   API\n      A contract.\n\n\
.. spec:: Discs\n   :id: S_2\n   :implements: S_1 , R_1\n\n   Body :need:`S_2`.\n\n\
.. entity-update:: S_2\n   :priority: low\n   :+implements: S_1\n";

#[test]
fn test_rename_answers_where_prepare_rename_does_and_rewrites_the_name_it_showed() {
    // Given
    let (workspace, mut state) = project_with("rename_agrees", EVERY_NAME);
    let index = workspace.uri("index.rst");
    let mut offered = 0;

    for (line, text) in (0..).zip(EVERY_NAME.lines()) {
        for character in 0..=u32::try_from(text.len()).expect("a short line") {
            // When
            let prepared = prepare_rename_at(&mut state, index.clone(), line, character);
            let renamed = rename_at(&mut state, index.clone(), line, character, "X_9");

            // Then
            let at = format!("{line}:{character} of {text:?}");
            match (prepared, renamed) {
                (Ok(None), Ok(None)) => {}
                (Err(prepared), Err(renamed)) => assert_eq!(prepared, renamed, "{at}"),
                (
                    Ok(Some(PrepareRenameResponse::RangeWithPlaceholder { range, .. })),
                    Ok(Some(edit)),
                ) => {
                    offered += 1;
                    assert!(
                        edits_by_file(edit)["index.rst"]
                            .iter()
                            .any(|edit| edit.range == range),
                        "{at}"
                    );
                }
                (prepared, renamed) => panic!("{at}: {prepared:?} but {renamed:?}"),
            }
        }
    }
    assert!(offered > 0);
}

#[test]
fn test_rename_counts_no_column_for_a_byte_order_mark() {
    // Given — a use on the first line of a closed file, behind the mark
    let guide = ("guide.rst", "\u{feff}See :ref:`install`.\n");
    let text = ".. _install:\n\nA\n=\n";
    let (workspace, mut state) = server_over("rename_byte_order_mark", &[guide], text);

    // When
    let edit = rename_at(&mut state, workspace.uri("notes.rst"), 0, 5, "setup");

    // Then — where the editor, which shows no mark, has the name
    let edits = edits_by_file(edit.expect("a rename").expect("an edit"));
    let range = Range::new(Position::new(0, 10), Position::new(0, 17));
    assert_eq!(edits["guide.rst"][0].range, range);
}
