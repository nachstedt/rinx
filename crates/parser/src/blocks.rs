//! Block-level parsing: the dispatch chain that turns a document's lines
//! into [`rinx_ast::Node`]s, and one module per block construct.
//!
//! [`dispatch`] owns the loop and the `parse` entry points; each construct
//! module is tried in turn and either claims some lines or declines.

mod block_marker;
mod block_quote;
mod bullet_list;
mod comment;
mod definition_list;
mod dispatch;
mod docinfo;
mod doctest_block;
mod duplicate_targets;
mod enumerated_list;
mod explicit_markup;
pub(crate) mod field_marker;
mod indented_block;
mod index_ids;
mod line_block;
mod literal_block;
mod option_list;
mod paragraph;
mod pending_noqa;
mod refused_roles;
mod simple_table;
mod splice;
mod substitutions;
mod table;
mod target;
mod transition;

#[cfg(test)]
mod anonymous_target_tests;
#[cfg(test)]
mod block_lines_tests;
#[cfg(test)]
mod definition_term_tests;
#[cfg(test)]
mod explicit_markup_pipeline_tests;
#[cfg(test)]
mod field_list_pipeline_tests;
#[cfg(test)]
mod indented_block_pipeline_tests;
#[cfg(test)]
mod letter_case_pipeline_tests;
#[cfg(test)]
mod marked_line_tests;
#[cfg(test)]
mod nesting_pipeline_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod simple_name_pipeline_tests;
#[cfg(test)]
mod tab_stop_pipeline_tests;
#[cfg(test)]
mod table_pipeline_tests;
#[cfg(test)]
mod text_end_pipeline_tests;
#[cfg(test)]
mod title_in_paragraph_tests;

pub(crate) use block_marker::opens_marked_block;
pub(crate) use comment::{is_empty_comment, opens_comment, starts_with_empty_comment};
pub use dispatch::{Parsed, PrefixParse, parse, parse_prefix};
pub(crate) use dispatch::{
    parse_blocks, parse_embedded_rst, refuse_deep_source, section_end, written_extent,
};
#[cfg(test)]
pub(crate) use dispatch::{
    parse_document, parse_placed, parse_source_map, placed_heading, unplaced, unplaced_node,
};
pub(crate) use docinfo::is_displayed;
pub(crate) use explicit_markup::{explicit_markup_text, span_in_block};
pub(crate) use pending_noqa::PendingNoqa;
pub(crate) use refused_roles::{
    REFUSED_ADDRESS, UNSUPPORTED_FOOTNOTE, refusal_diagnostic, report_refused_roles,
    unsupported_in_markdown,
};
pub use target::target_destination_start;
