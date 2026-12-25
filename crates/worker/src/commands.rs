//! One module per CLI subcommand, each pairing a pure `process_*` function
//! (testable without file I/O) with the thin `cmd_*` wrapper that does the
//! reads and writes — the split `main.rs`'s dispatcher calls into.
//!
//! [`parse`], [`validate_toctree`], [`extract_doctests`] and
//! [`embed_assets`] are the per-document Phase 1 actions; [`index`] is the
//! single Phase 2 merge;
//! [`render`], [`genindex`], [`modindex`], [`inventory`], [`search_page`] and
//! [`search_symbols`] are Phase 3, [`validate_assets`] checks the
//! bundled images and downloads after it, and [`lsp`] serves the language
//! server over stdio, the editor's preview included. [`artifact_json`] reads an
//! earlier phase's output back, [`cli_args`] holds the flag parsing
//! they share, [`site_targets`] what [`inventory`] and [`search_symbols`]
//! both list, [`diagnostics`] the warning formatting [`parse`] and
//! [`render`] share — each filtering through `rinx_ast::retain_reportable`
//! first, the `.. noqa:` filter the language server shares — and
//! [`parse_files`] the filesystem loader that resolves `.. csv-table::`'s
//! `:file:` option for both of them. [`relocated_files`] locates what a Bazel
//! rule generated for it and [`embed_assets`]. [`entity_json_schema`] and
//! [`diagnostic_codes_rst`] are developer tooling, regenerating checked-in
//! files, [`needs_schema`] converts a sphinx-needs configuration into an
//! entity schema for a project migrating to the build, and [`init`] writes
//! such a project's whole build.

mod artifact_json;
mod cli_args;
mod diagnostic_codes_rst;
mod diagnostics;
mod embed_assets;
mod entity_json_schema;
mod entity_schema;
mod extract_doctests;
mod genindex;
mod index;
mod init;
mod inventory;
mod lsp;
mod modindex;
mod needs_schema;
mod parse;
mod parse_files;
mod parse_inputs;
mod relocated_files;
mod render;
mod search_page;
mod search_symbols;
mod site_targets;
mod validate_assets;
mod validate_toctree;
mod written_references;

pub(crate) use diagnostic_codes_rst::cmd_diagnostic_codes_rst;
pub(crate) use embed_assets::cmd_embed_assets;
pub(crate) use entity_json_schema::cmd_entity_json_schema;
pub(crate) use extract_doctests::cmd_extract_doctests;
pub(crate) use genindex::cmd_genindex;
pub(crate) use index::cmd_index;
pub(crate) use init::cmd_init;
pub(crate) use inventory::cmd_inventory;
pub(crate) use lsp::cmd_lsp;
pub(crate) use modindex::cmd_modindex;
pub(crate) use needs_schema::cmd_needs_schema;
pub(crate) use parse::cmd_parse;
pub(crate) use render::cmd_render;
pub(crate) use search_page::cmd_search_page;
pub(crate) use search_symbols::cmd_search_symbols;
pub(crate) use validate_assets::cmd_validate_assets;
pub(crate) use validate_toctree::cmd_validate_toctree;
