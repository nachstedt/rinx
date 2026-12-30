//! Directives as reStructuredText writes them: from the `.. name::` marker and
//! the lines indented below it to a `DirectiveInvocation`.
//!
//! [`parse`] recognizes the marker by the grammar in [`marker`], collects the
//! lines belonging to it ([`body`]) and has [`reader`] split them as docutils
//! does, options included ([`option_lines`]). A substitution definition,
//! which embeds a directive, is read by [`substitution_definition`] after
//! [`substitution_marker`]. What a name means and what
//! becomes of the invocation is `super::dispatch`'s business, for every
//! syntax alike.

mod body;
mod marker;
mod marker_syntax;
mod option_lines;
mod parse;
mod reader;
mod substitution_definition;
mod substitution_marker;

pub(crate) use body::collect_directive_body;
pub(crate) use marker::opens_directive;
pub(in crate::directives) use option_lines::split_field_options;
#[cfg(test)]
pub(in crate::directives) use option_lines::{option_line, scan_option_lines};
pub(crate) use parse::try_parse_directive;
#[cfg(test)]
pub(in crate::directives) use reader::{test_invocation, written_after_blank};
#[cfg(test)]
pub(in crate::directives) use substitution_definition::try_parse_substitution_definition;
