//! Body rendering: the node dispatcher that turns a document's
//! [`rinx_ast::Node`]s into HTML, and one module per block construct.
//!
//! [`dispatch`] owns the traversal and the entry points the crate root calls;
//! every other module here is something it delegates to — [`admonitions`],
//! [`block_quote`], [`data_table`], [`table_directive`] (`.. table::`, sharing
//! [`table_shell`]'s presentation-shell helpers with `data_table`),
//! [`doctest`], [`glossary`], [`image`], [`figure`], [`line_block`],
//! [`lists`], [`option_list`], [`tables`], [`directive_error`]
//! (the two nodes a directive that could not become content degrades to),
//! [`target_anchor`] (whether a label needs an `<a id>` of its own),
//! [`contents`] (the
//! local, single-document table of contents `.. contents::` renders — not to
//! be confused with the cross-document toctree sidebar markup in `crate::nav`),
//! and the domain-object directives in [`domain_object`].
//! Inline markup inside these constructs goes to [`crate::inline`].
//! [`table_test_support`] holds fixtures `data_table`'s and
//! `table_directive`'s tests share. The `_images/` path arithmetic every
//! picture on the page shares — an authored image and a compiled
//! `.. plantuml::` diagram alike — is the crate root's `asset_href`, since
//! `:download:` links use it too.

mod admonitions;
mod block_quote;
mod button_link;
mod chart_counts;
mod chart_figure;
#[cfg(test)]
mod chart_test_support;
mod code_block;
mod container;
mod contents;
mod data_table;
mod diagram_figure;
mod directive_error;
mod dispatch;
mod doctest;
mod domain_object;
mod dropdown;
mod entity;
mod entity_bar;
mod entity_flow;
mod entity_pie;
mod entity_sequence;
mod entity_table;
mod entity_update;
mod figure;
mod glossary;
mod grid;
mod image;
mod line_block;
mod lists;
mod markup_example;
mod math;
mod option_list;
mod page_sections;
#[cfg(test)]
pub(crate) mod render_test_support;
mod rst_example;
mod rubric;
mod source_line;
mod table_directive;
mod table_shell;
#[cfg(test)]
mod table_test_support;
mod tables;
mod target_anchor;
mod uml;

pub(crate) use dispatch::render_nodes;
pub use entity::{EntityTemplates, load_entity_templates};
pub(crate) use entity_update::EntityUpdateVisibility;
pub(crate) use page_sections::{CurrentSection, render_object_content, title_section};
// Reused by `crate::inline::image` for an `InlineImage` node, whose `<img>`
// element is built exactly the same way as a standalone `.. image::`'s.
pub(crate) use image::render_linked_image;
