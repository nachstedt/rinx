//! One module per CLI subcommand, each pairing a pure `process_*` function
//! (testable without file I/O) with the thin `cmd_*` wrapper that does the
//! reads and writes — the split `main.rs`'s dispatcher calls into.
//!
//! [`parse`], [`validate_toctree`], [`extract_doctests`] and
//! [`embed_assets`] are the per-document Phase 1 actions, and
//! [`rename_document`] places their results in a site of another repository;
//! [`index`] is the single Phase 2 merge;
//! [`render`], [`genindex`], [`modindex`], [`inventory`], [`search_page`] and
//! [`search_symbols`] are Phase 3, [`validate_assets`] checks the
//! bundled images and downloads after it, [`merge_warnings`] makes one report of
//! the [`build_warning`]s every phase wrote beside its output, and [`lsp`] serves the language
//! server over stdio, the editor's preview included. [`artifact_json`] reads an
//! earlier phase's output back, [`cli_args`] holds the flag parsing
//! they share, [`site_targets`] what [`inventory`] and [`search_symbols`]
//! both list, [`diagnostics`] how [`parse`], [`index`] and
//! [`render`] place what they found — each filtering through `rinx_ast::retain_reportable`
//! first, the `.. noqa:` filter the language server shares — and
//! [`parse_files`] the filesystem loader that resolves `.. csv-table::`'s
//! `:file:` option for both of them. [`relocated_files`] locates what does
//! not lie at its project path for it and [`embed_assets`], and [`shown_paths`]
//! says which path a message shows for a file. [`entity_json_schema`] and
//! [`diagnostic_codes_rst`] are developer tooling, regenerating checked-in
//! files, [`needs_schema`] converts a sphinx-needs configuration into an
//! entity schema for a project migrating to the build, and [`init`] writes
//! such a project's whole build.

mod artifact_json;
mod build_warning;
mod cli_args;
mod command_line;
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
mod merge_warnings;
mod modindex;
mod needs_schema;
mod parse;
mod parse_files;
mod parse_inputs;
mod relocated_files;
mod rename_document;
mod render;
mod search_page;
mod search_symbols;
mod shown_paths;
mod site_targets;
mod subcommands;
mod validate_assets;
mod validate_toctree;
mod written_references;

pub(crate) use command_line::check_command_line;
use diagnostic_codes_rst::cmd_diagnostic_codes_rst;
use embed_assets::cmd_embed_assets;
use entity_json_schema::cmd_entity_json_schema;
use extract_doctests::cmd_extract_doctests;
use genindex::cmd_genindex;
use index::cmd_index;
use init::cmd_init;
use inventory::cmd_inventory;
use lsp::cmd_lsp;
use merge_warnings::cmd_merge_warnings;
use modindex::cmd_modindex;
use needs_schema::cmd_needs_schema;
use parse::cmd_parse;
use rename_document::cmd_rename_document;
use render::cmd_render;
use search_page::cmd_search_page;
use search_symbols::cmd_search_symbols;
pub(crate) use subcommands::SUBCOMMANDS;
use validate_assets::cmd_validate_assets;
use validate_toctree::cmd_validate_toctree;
