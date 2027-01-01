//! Markdown that rinx has nothing to do with, such as a README: an editor
//! hands the server every Markdown file, and about those it says nothing.

use lsp_types::Uri;

use super::state::ServerState;

impl ServerState {
    /// Whether the open file at `uri` is Markdown that no project holds and
    /// no document includes. While the workspace scan runs none is, since its
    /// project may still be found.
    ///
    /// A file in reStructuredText never is: next to nobody writes that for
    /// another tool.
    pub(super) fn is_foreign_markdown(&self, uri: &Uri) -> bool {
        self.scan.is_none()
            && self.tracked.get(uri).is_some_and(|tracked| {
                tracked.project.is_none() && self.is_markdown(uri) && !self.graph.is_included(uri)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use crate::project::is_conf;
    use lsp_server::{Request, Response};
    use serde_json::{Value, json};
    use std::path::Path;

    const PAGE: &str = "# Title\n\n```{note}\nText\n```\n";

    /// A project in `docs/`, whose page includes `part.md` and shows the source
    /// of a README outside it, beside a change log in reStructuredText; every
    /// file is open.
    fn opened(name: &str) -> (Workspace, ServerState) {
        let index = "# Home\n\n```{include} ../part.md\n```\n\n\
                     ```{literalinclude} ../README.md\n```\n";
        let files = [
            ("MODULE.bazel", ""),
            ("README.md", PAGE),
            ("part.md", PAGE),
            ("CHANGES.rst", "Title\n=====\n\n.. note::\n\n   Text\n"),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            ("docs/index.md", index),
        ];
        let (workspace, mut state) = scanned(name, &files);
        for (file, text) in files[1..]
            .iter()
            .filter(|(file, _)| !is_conf(Path::new(file)))
        {
            handle_notification(&mut state, workspace.open(file, text));
        }
        (workspace, state)
    }

    /// The answer to `method` about the start of `file`.
    fn ask(workspace: &Workspace, state: &mut ServerState, method: &str, file: &str) -> Response {
        let params = json!({
            "textDocument": { "uri": workspace.uri(file) },
            "position": { "line": 2, "character": 4 },
        });
        handle_request(state, Request::new(1.into(), method.to_string(), params))
    }

    #[test]
    fn test_only_markdown_that_nothing_includes_is_foreign() {
        // Given
        let (workspace, state) = opened("foreign_which");

        // When
        let is_foreign = |file: &str| state.is_foreign_markdown(&workspace.uri(file));

        // Then
        assert!(is_foreign("README.md"));
        for file in ["part.md", "CHANGES.rst", "docs/index.md", "docs/conf.py"] {
            assert!(!is_foreign(file), "{file}");
        }
    }

    #[test]
    fn test_no_markdown_is_foreign_while_the_scan_runs() {
        // Given
        let workspace = Workspace::new("foreign_scan", &[("README.md", PAGE)]);
        let (mut state, _) = workspace.server(false);
        handle_notification(&mut state, workspace.open("README.md", PAGE));

        // When
        let is_foreign = state.is_foreign_markdown(&workspace.uri("README.md"));

        // Then
        assert!(!is_foreign);
    }

    #[test]
    fn test_nothing_is_answered_about_foreign_markdown() {
        // Given
        let (workspace, mut state) = opened("foreign_answers");

        for method in [
            "textDocument/documentSymbol",
            "textDocument/foldingRange",
            "textDocument/semanticTokens/full",
        ] {
            // When
            let readme = ask(&workspace, &mut state, method, "README.md");
            let part = ask(&workspace, &mut state, method, "part.md");

            // Then
            let readme = readme.response_result.expect("an answer");
            assert_eq!(readme, Value::Null, "{method}");
            let part = part.response_result.expect("an answer");
            assert!(!part.is_null() && part != json!([]), "{method}: {part}");
        }
    }

    #[test]
    fn test_foreign_markdown_has_no_preview() {
        // Given
        let (workspace, mut state) = opened("foreign_preview");

        // When
        let readme = ask(&workspace, &mut state, "rinx/preview", "README.md");
        let page = ask(&workspace, &mut state, "rinx/preview", "docs/index.md");

        // Then
        let refusal = readme.response_result.expect_err("a refusal").message;
        assert!(refusal.starts_with("no project"), "{refusal}");
        assert!(page.response_result.is_ok());
    }

    #[test]
    fn test_document_project_names_the_project_holding_a_document() {
        // Given
        let (workspace, mut state) = opened("foreign_project");
        let mut project = |file: &str| {
            let response = ask(&workspace, &mut state, "rinx/documentProject", file);
            response.response_result.expect("an answer")
        };

        // When / Then
        assert_eq!(
            project("docs/index.md"),
            json!({ "kind": "sphinx", "conf": "docs/conf.py" })
        );
        assert_eq!(project("CHANGES.rst")["kind"], "folder");
        for file in ["README.md", "part.md", "docs/conf.py"] {
            assert_eq!(project(file), Value::Null, "{file}");
        }
    }
}
