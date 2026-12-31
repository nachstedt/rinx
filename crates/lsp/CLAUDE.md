# Notes on the language server (`rinx_lsp`) and the editors

- **Parity with the build is the promise** (ADR-038): the server reports what `rinx parse` warns, file by file (`crates/worker/tests/integration/lsp_parity.rs`). Reuse the build's code (parser, analyzer fold, renderer resolution, `render_document_page`) rather than reimplementing a question.
- `server/` follows the pure/IO split: handlers map state plus one message to the messages to send, tested directly and over `Connection::memory()`; `run.rs` is the thin loop.
- `position.rs` is the one place rinx's 1-based columns become the protocol's 0-based UTF-16/UTF-32 ones. The text of an open document never holds a byte order mark; `server/byte_order_mark.rs` moves the columns in the messages of a client that sent one.
- `strictness.rs` is the one place a diagnostic's severity is decided, keyed on `DiagnosticSubject`, never the message.
- Completion in Markdown asks the parser what stands at the cursor (`completion/markdown/`): the line is finished in place and parsed with the text above it, and with the rest of its paragraph where code may end below. Do not decide it from the characters alone. What completes in one format has a twin in `server/markdown_completion_tests.rs`.
- A rename is offered only after each file it changes was parsed again and reads as before but for the name (`server/renames.rs`), and each link of the project was resolved with the new texts and leads where it did (`project/index/link_change.rs`): ask that, not which kinds of things a name may clash with. A new place that writes a name gets a `NameForm`, not an exception there.
- An editor hands the server every README. `server/foreign.rs` decides which Markdown is none of rinx's, and requests about it are answered with `null` in one place (`handle_request`), not in each feature.
- The server never touches the network. Inventories are fetched by the client on request, and only when it opts in.
- Projects are discovered from the folder (a Sphinx `conf.py`, read without running it through `rinx_pyconf`) or from a Bazel site's `lsp_manifest.json`. Every feature reads the resulting `ProjectModel`.
- The preview is a `rinx/preview` request rendered by the same call as the build's render action. The VS Code extension (`editors/vscode/`) only displays it; diagrams in the preview are drawn by `@plantuml/core` in the webview, never a JVM.
- Configuration snippets for other editors live in `editors/{neovim,helix,emacs}/` and are included by `docs/editors.rst` and run by `editors/run-tests.sh` — change a snippet and its test together.
