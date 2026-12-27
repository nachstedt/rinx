# Notes on `rinx_renderer`

- The renderer performs no I/O: it returns what must be written (e.g. `RenderOutput::diagram_sources`) and the worker writes it.
- Each third-party backend is contained in one module (`highlight.rs` for syntect, `math.rs`, `octicon.rs`, `chart/` for plotters) and must never reach a `.ast` file.
- `math-core` recurses without a limit, so `math/nesting.rs` refuses a formula that nests too deeply before the conversion. A `math-core` update that adds a command taking an argument needs it in `math/meaning.rs`. One that lets `\mathrel\Big|` stretch makes `math/stretch.rs` and the `debug-assertions` of its renderer (`Cargo.toml`, `MODULE.bazel`) obsolete.
- Every index-resolved role splits into a resolution and its HTML writer, and `ReferenceResolver` (`reference_target.rs`) reuses the resolution. The language server's hover, go-to-definition and completion therefore never describe a link the page would not write. Keep new roles to that split.
- Inline content writes its links through `link.rs` only, which leaves out an `<a>` inside another. RST never nests them, so no RST test notices a writer that forgets; a test in `link.rs` does. A reference that leads nowhere goes through `write_broken_link`, which marks it inside a link too. An `<a>` in raw HTML is the author's and stays.
- A path of the site becomes a URL in `rinx_index::relative_href` only, which percent-encodes it as Sphinx does. Never build an `href` or `src` from a path otherwise, nor encode what that function returns.
- External (intersphinx) lookup: a local definition always wins, then Sphinx's order. Inventories are pruned to the targets documents write, which is exact only because an external lookup never scope-qualifies a name — keep it that way, or widen the pruning with it.
- The index stores the toctree *graph*, not a flattened navigation tree; the renderer expands it per directive (`docs/decisions/005-toctree-model.md`).
- Every `<table>` the renderer writes goes through `render_in_table_wrapper` (`table_wrapper.rs`): the default theme scrolls a wide table in that box, and keeps the whole page still.
- `highlight.rs` returns one HTML string per line and rebalances `<span>`s per line, because `:linenos:` and `:emphasize-lines:` address single lines.
- What a full-text search must not read (a list of links, a number the navigation gives) is passed to `RenderCtx::leave_unsearched` where it is written. Text that changes with the navigation and is not, runs Pagefind over the whole site again (`tests/test_search_cache_firewall.sh`).
