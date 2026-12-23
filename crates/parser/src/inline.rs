//! Inline markup parsing: everything that turns a paragraph's raw text into
//! [`rinx_ast::InlineNode`]s.
//!
//! [`text`] drives the scan and owns the entry point; it consults
//! [`regexes`] for what to look for, [`markup`] for emphasis/strong/literal
//! spans, [`simple_reference`] for `name_` and `name__`, keeping what each
//! found ahead in [`scan_ahead`] and reading a role right where it resumed
//! through [`anchored`], and [`dispatch`] to build a node once something
//! matches — which in turn hands the domain roles to [`roles`].
//! [`interpreted`] is text in backquotes with no role before it: it reads the
//! role written after, or the default role, and builds the node through that
//! same dispatch. It also decides which backquote closes any of these, a
//! role's text included; [`backquotes`] reads what stands between the two,
//! and [`phrase_reference`] builds a reference written `` `like this`_ ``.
//! [`escapes`], [`punctuation`], [`simple_name`] and [`typography`] are the
//! text-level primitives the rest is phrased in; [`simple_name`]'s predicate
//! is re-exported for whatever else must have such a name — a role, a
//! directive — and for an editor deciding whether one needs backquotes.
//! [`named_role`] reads the opening of a role whose name is not in the table.
//! [`link_destination`] reads what an embedded reference or a hyperlink
//! target leads to, by [`uri`]'s reading of what a URI is, and is re-exported
//! for the block-level target parser.
//! [`source_map`] is what lets a matched role report where it was written:
//! block-level parsing reflows text before the scan sees it, so the mapping
//! back to the `.rst` has to be recorded while that reflow happens.
//! `is_fixed_role_name` is re-exported for `.. role::`, which must refuse a
//! name this scan would match as something else, and `find_role_kind` for a default role, which must be one it can match.
//! The escape primitives are re-exported for the block-level target parser,
//! which reads a target's name with the same escapes.

mod anchored;
mod backquotes;
mod dispatch;
mod escapes;
mod interpreted;
mod link_destination;
mod markup;
mod named_role;
mod phrase_reference;
mod punctuation;
mod regexes;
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

pub(crate) use escapes::{EscapedText, is_escaped_at, unescape};
pub use interpreted::read_role;
pub(crate) use interpreted::{find_role_kind, is_fixed_role_in};
pub(crate) use link_destination::read_target_destination;
pub use punctuation::can_precede_start_string as can_precede_inline_markup;
pub use regexes::is_fixed_role_name;
pub use regexes::role_specs;
pub use roles::spec::{ExternalPrefix, RoleSpec};
pub use simple_name::is_simple_reference_name;
pub(super) use source_map::SourceMap;
pub(super) use text::{
    has_substitution, parse_inline_text_mapped, parse_named_inline_text, parse_titling_inline_text,
};
pub(crate) use unknown_role::meant_role_question;
pub use unknown_role::unsupported_role_names;
