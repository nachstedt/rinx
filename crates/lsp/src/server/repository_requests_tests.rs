//! Every request about a document, at names and blocks all over this repository's
//! own pages: none of them panics, and what a rename or a quick fix writes reads
//! as the page did.

use std::path::Path;

use super::test_support::*;
use lsp_types::{CodeAction, Range, TextEdit};
use rinx_ast::{DiagnosticCode, Span};

/// How many places of one page are asked about, spread evenly over it. Asking at
/// all of them takes minutes.
const PLACES_PER_PAGE: usize = 6;

/// The codes of what the parser finds in `text`, the page called `page`.
fn found_in(page: &str, text: &str) -> Vec<DiagnosticCode> {
    let document = rinx_parser::parse(page, text, &rinx_parser::ParseCtx::default()).document;
    let kept = rinx_ast::retain_reportable(&document.diagnostics, &document.suppressions);
    kept.map(|found| found.code).collect()
}

/// `codes` without the one about the two sources of an example. A rename changes
/// a name in the reStructuredText of a `.. markup-example::` and not in its
/// Markdown, and the parser then rightly says that they differ (ADR-055).
///
/// These pages are read without their entity types, too. An entity with a directive
/// in it is then an unknown directive, which quotes its source, so it differs from
/// the start.
fn without_differing_examples(codes: Vec<DiagnosticCode>) -> Vec<DiagnosticCode> {
    let differ = DiagnosticCode::MarkupExampleResultsDiffer;
    codes.into_iter().filter(|code| *code != differ).collect()
}

/// The edits `edit` makes to the page at `uri`.
fn edits_of(edit: Option<lsp_types::WorkspaceEdit>, uri: &Uri) -> Vec<TextEdit> {
    let changes = edit.and_then(|edit| edit.changes);
    changes
        .and_then(|mut changes| changes.remove(uri))
        .unwrap_or_default()
}

/// Asks all there is to ask about the text `text` of the file `file`, opened as
/// `page`, and returns how many places were asked about.
fn ask_everything(
    (workspace, state): &mut (Workspace, ServerState),
    page: &str,
    file: &Path,
    text: &str,
) -> usize {
    let uri = workspace.uri(page);
    handle_notification(state, workspace.open(page, text));
    let _ = render_all(state);
    let _ = state.folding_ranges(&uri);
    let _ = state.document_symbols(&uri);
    let _ = state.semantic_tokens(&uri, None);
    let parsed = &state.tracked[&uri].parsed;
    let syntax = &parsed.source_map.syntax;
    let tokens = syntax.tokens.iter().map(|token| token.span);
    let blocks = syntax.blocks.iter().map(|block| block.lines);
    let mut places: Vec<Range> = tokens
        .chain(blocks)
        .filter(|span: &Span| span.file.is_none())
        .map(|span| crate::position::to_lsp_range(span, &parsed.text, state.encoding))
        .collect();
    places.sort_by_key(|range| (range.start, range.end));
    places.dedup();
    let step = places.len().div_ceil(PLACES_PER_PAGE).max(1);
    let places: Vec<Range> = places.into_iter().step_by(step).collect();
    let found = found_in(page, text);
    for range in &places {
        let at = range.start;
        let _ = state.hover(&uri, at);
        let _ = state.definition(&uri, at);
        let _ = state.references(&uri, at, true);
        let prepared = state.prepare_rename(&uri, at);
        let renamed = state.rename(&uri, at, "renamed-here");
        assert!(
            prepared.is_ok() || renamed.is_err(),
            "{}: {at:?}",
            file.display()
        );
        if let Ok(edit @ Some(_)) = renamed {
            let after = edited(text, edits_of(edit, &uri));
            assert_ne!(after, text);
            let left = without_differing_examples(found_in(page, &after));
            let found = without_differing_examples(found.clone());
            assert_eq!(left, found, "{}: {at:?}", file.display());
        }
        let actions: Vec<CodeAction> = state.code_actions(&uri, *range, None);
        for action in actions {
            let after = edited(text, edits_of(action.edit, &uri));
            let left = found_in(page, &after);
            let line = range.start.line;
            assert!(
                left.len() <= found.len(),
                "{} {line}: {} {left:?} {found:?}",
                file.display(),
                action.title
            );
        }
    }
    places.len()
}

#[test]
fn test_only_the_code_about_differing_examples_is_left_out() {
    // Given
    let text = ".. markup-example::\n\n   .. rst-example::\n\n      a\n\n   \
                .. myst-example::\n\n      b\n\n.. nonsense::\n";
    let found = found_in("page.rst", text);
    assert_eq!(found.len(), 2, "{found:?}");

    // When
    let left = without_differing_examples(found);

    // Then
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(!left.contains(&DiagnosticCode::MarkupExampleResultsDiffer));
}

#[test]
fn test_every_request_is_answered_all_over_the_repositorys_pages() {
    for suffix in ["md", "rst"] {
        // Given
        let conf = "extensions = ['myst_parser']\nmyst_heading_anchors = 3\n";
        let page = format!("page.{suffix}");
        let files = [("conf.py", conf), (page.as_str(), "")];
        let mut server = scanned(&format!("repository_requests_{suffix}"), &files);

        // When / Then
        let mut asked = 0;
        for file in repository_files(suffix) {
            let text = std::fs::read_to_string(&file).expect("a text");
            asked += ask_everything(&mut server, &page, &file, &text);
        }
        assert!(asked > 100, "{suffix}: {asked}");
    }
}
