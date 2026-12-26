//! Lowering Markdown: from the syntax tree of [`rinx_markdown`] to the nodes
//! reStructuredText is parsed into. `docs/decisions/054-myst-markdown.md`
//! says what each construct becomes.
//!
//! The rest of the parser reaches Markdown through two functions, each called
//! by the one that reads the same kind of text in either format:
//! [`parse_markdown_blocks`] by `parse_blocks`, [`read_markdown_text`] by the
//! inline scan. What nothing gives a meaning yet is shown as written and
//! reported.

mod address_parts;
mod attributes;
mod block_attributes;
mod blocks;
mod code;
mod containers;
mod destination;
mod directives;
mod front_matter;
mod glossary;
mod headings;
mod html;
mod inlines;
mod links;
mod lists;
mod math;
mod page_head;
mod places;
mod refused;
mod roles;
mod slugs;
mod state;
mod substitutions;
mod tables;
mod targets;
mod title_heading;
mod transitions;

#[cfg(test)]
mod attribute_pipeline_tests;
#[cfg(test)]
mod block_attribute_pipeline_tests;
#[cfg(test)]
mod directive_position_tests;
#[cfg(test)]
mod fence_as_directive_pipeline_tests;
#[cfg(test)]
mod front_matter_pipeline_tests;
#[cfg(test)]
mod inline_pipeline_tests;
#[cfg(test)]
mod link_setting_pipeline_tests;
#[cfg(test)]
mod noqa_pipeline_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod position_tests;
#[cfg(test)]
mod substitution_pipeline_tests;
#[cfg(test)]
mod test_support;

pub(crate) use attributes::quoted_attribute;
pub(crate) use blocks::parse_markdown_blocks;
pub use destination::written_link_target;
pub(crate) use inlines::{markdown_name, read_markdown_text};
pub use page_head::{front_matter_lines, front_matter_substitutions};
pub(crate) use refused::fence_source;
pub use slugs::SlugPreset;
pub(crate) use state::{MarkdownAbove, MarkdownState};
pub(crate) use substitutions::OpenSubstitution;
