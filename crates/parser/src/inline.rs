//! Inline markup parsing: everything that turns a paragraph's raw text into
//! [`rinx_ast::InlineNode`]s.
//!
//! [`text`] drives the scan and owns the entry point; it consults
//! [`role_opening`] for a role written before its text, [`markup`] for
//! emphasis/strong/literal spans, [`simple_reference`] for `name_` and
//! `name__`, keeping what each found ahead in [`scan_ahead`].
//!
//! A role reaches [`dispatch`] as a [`role_invocation`]: its name, its text
//! and its source, without the markup around them, so that every place and
//! every syntax a role is written in shares what follows. Its name is split by
//! [`role_name`] and looked up in [`role_table`], the schema and the document,
//! and its node is built by its handler in [`roles`].
//!
//! [`interpreted`] is text in backquotes with no role before it, to which the
//! role written after, or the default role, applies. It also decides which
//! backquote closes any of these, a role's text included; [`phrase_reference`]
//! builds a reference written `` `like this`_ ``.
//! [`escapes`], [`punctuation`], [`simple_name`] and [`typography`] are the
//! text-level primitives the rest is phrased in; [`simple_name`]'s predicate
//! is re-exported for whatever else must have such a name — a role, a
//! directive — and for an editor deciding whether one needs backquotes.
//! [`link_destination`] reads what an embedded reference or a hyperlink
//! target leads to, by [`uri`]'s reading of what a URI is, and is re-exported
//! for the block-level target parser.
//! [`source_map`] is what lets a matched role report where it was written:
//! block-level parsing reflows text before the scan sees it, so the mapping
//! back to the `.rst` has to be recorded while that reflow happens.
//! `is_fixed_role_in` is re-exported for `.. role::`, which must refuse a name
//! the role table answers to, and `is_known_role` for a default role, which
//! must be a role.
//! The escape primitives are re-exported for the block-level target parser,
//! which reads a target's name with the same escapes.

mod backquotes;
mod dispatch;
mod escapes;
mod interpreted;
mod link_destination;
mod markup;
mod phrase_reference;
mod punctuation;
mod role_invocation;
mod role_name;
mod role_opening;
mod role_table;
mod roles;
mod scan_ahead;
mod simple_name;
mod simple_reference;
mod source_map;
mod syntax;
mod text;
mod typography;
mod unknown_role;
mod uri;

#[cfg(test)]
mod code_pipeline_tests;
#[cfg(test)]
mod end_string_pipeline_tests;
#[cfg(test)]
mod index_pipeline_tests;
#[cfg(test)]
mod interpreted_pipeline_tests;
#[cfg(test)]
mod other_domain_pipeline_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod registry_pipeline_tests;
#[cfg(test)]
mod script_pipeline_tests;
#[cfg(test)]
mod start_string_pipeline_tests;
#[cfg(test)]
mod test_support;

pub(crate) use dispatch::verbatim_role_node;
pub(crate) use escapes::{EscapedText, MARKER, is_escaped_at, unescape};
pub use interpreted::read_role;
pub(crate) use link_destination::read_target_destination;
pub use punctuation::can_precede_start_string as can_precede_inline_markup;
pub(crate) use role_invocation::{is_fixed_role_in, is_known_role, is_title_reference_role};
pub use role_table::{is_fixed_role_name, role_specs};
pub use roles::spec::{ExternalPrefix, RoleSpec};
pub(crate) use simple_name::is_name_char;
pub use simple_name::is_simple_reference_name;
pub(super) use source_map::SourceMap;
pub(crate) use syntax::reference_range;
pub(super) use text::{
    has_substitution, parse_inline_text_mapped, parse_named_inline_text, parse_titling_inline_text,
    shown_nodes, titling_nodes,
};
pub(crate) use unknown_role::meant_role_question;
pub use unknown_role::unsupported_role_names;
