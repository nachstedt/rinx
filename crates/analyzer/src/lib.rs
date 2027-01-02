//! The analyzer module represents the global indexing phase.
//!
//! It builds a `ProjectIndex` — a global symbol table containing cross-reference
//! targets, document titles, and a hierarchical navigation tree derived from
//! toctree directives.
//!
//! `document_index` does the per-document walk (and delegates domain objects
//! to `domain_object_index` and toctrees to `nav_tree`); `project_index`
//! merges every document's result into the one global index.
//! `rinx_ast`'s `normalize_path`, re-exported below, resolves the
//! `.`/`..` components in the document paths a toctree may name.

mod declarations;
mod definition_spans;
mod document_analysis;
mod document_duplicates;
mod document_index;
mod domain_object_index;
mod duplicate_definitions;
mod duplicate_docnames;
mod element_numbering;
mod entity_index;
mod entity_update_apply;
mod entity_update_index;
mod label_aliases;
mod linked_headings;
mod markdown_links;
mod nav_diagnostics;
mod numbering_steps;
mod outline;
mod page_order;
mod project_index;
mod section_numbering;
#[cfg(test)]
mod test_support;

pub use declarations::{
    DeclaredFiles, RequiredDeclarations, disabled_diagrams, embedded_image_paths, refused_assets,
    required_declarations, undeclared_assets,
};
pub use document_analysis::DocumentAnalysis;
pub use document_duplicates::report_duplicate_definitions;
pub use document_index::analyze;
pub use duplicate_docnames::duplicate_docname;
// `normalize_path` lives in `rinx_ast`, which is the only crate both
// its callers — toctree entry resolution and image URI resolution — are
// allowed to share; re-exported here so the worker's existing import keeps
// working.
pub use element_numbering::assign_element_numbers;
pub use entity_update_apply::matched_entities;
pub use nav_diagnostics::DocumentDiagnostics;
pub use project_index::{
    IndexSettings, ProjectIndexBuild, build_project_index, build_project_index_from_analyses,
    build_project_index_reporting,
};
pub use rinx_toctree::normalize_path;
