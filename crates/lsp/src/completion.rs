//! Completing a role's target from the workspace index, a directive's name,
//! option or option value from the parser's specs, and a role's name from
//! its role table.
//!
//! [`context`] reads which role's target the cursor is in from its line,
//! [`doc_name`] writes a document's name the way `:doc:` reads it, and
//! [`targets`] turns a project index into the targets that role may name,
//! each checked by the resolver the page is rendered with.
//! [`directive_context`] reads which directive name, option or value the
//! cursor is typing from the lines around it, and [`directive_items`] turns
//! the directive specs into the items for it — for a relation's value, the
//! project's entity ids from [`entity_id_items`]. [`role_name_context`] reads
//! which role name the cursor is typing, and [`role_name_items`] turns the
//! parser's role table, the schema's roles and the document's own into the
//! items for it.
//!
//! All that is for reStructuredText. [`markdown`] reads the same contexts where
//! Markdown writes them, for the same items. [`noqa_codes`] and [`file_items`]
//! serve both.

mod context;
mod directive_context;
mod directive_items;
mod doc_name;
mod entity_id_items;
mod file_items;
mod markdown;
mod noqa_codes;
mod role_name_context;
mod role_name_items;
mod targets;

pub use context::{RoleContext, WrittenRole, is_probed_in_literal, role_at};
pub use directive_context::{
    DirectiveContext, FenceRest, ValueContext, directive_at, identity_marker_line, on_option_marker,
};
pub use directive_items::{
    DirectiveVocabulary, ItemStyle, TextFormat, directive_items, relation_target_at,
};
pub use file_items::file_items;
pub use markdown::{
    Destination, DestinationContext, Opened, ProbedLink, embedded_rst, front_matter_at,
    front_matter_items, identity_line, is_fence_closed, is_readable_name, language_items,
    line_without_closers, longer_fences_around, longest_backtick_run, markdown_role_insertion,
    openings, option_line, probed_link, scheme_items, substitution_items, written_destination,
    written_value,
};
pub use noqa_codes::{noqa_code_at, noqa_code_items};
pub use role_name_context::{RoleNameContext, role_name_at};
pub use role_name_items::{RoleVocabulary, role_name_insertion, role_name_items};
pub use targets::{PLACEHOLDER, ProbeEnd, TargetQuestion, is_scoped, probe_text, target_items};
