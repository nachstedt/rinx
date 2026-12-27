//! Directive parsing: every directive, whatever syntax it is written in.
//!
//! [`rst_block`] reads a directive as reStructuredText writes it and
//! [`fence_block`] as Markdown does; [`dispatch`]
//! says what its name means and routes it by that. [`spec`] is the table of
//! every directive this build implements by a fixed name — each one's spec
//! lives in the module that parses it — and what [`dispatch`] matches a name's
//! kind against, so a directive cannot be named without being dispatched, nor
//! dispatched without being named; [`invocation`] is what every one of them is
//! interpreted from, whatever syntax it is written in, so one signature serves
//! all. Each directive family then owns its own module — [`domains`] for the
//! domain objects (`.. py:function::`, `.. c:struct::`, `.. option::`),
//! [`data_table`] for the two table directives that share an AST node,
//! [`table`] for `.. table::` (which wraps a grid/simple table rather than
//! being one itself), and one apiece for the rest. [`table_options`] and
//! [`table_widths`] sit flat here rather than under [`data_table`]: their five
//! options (`widths`, `width`, `align`, `class`, `name`) are shared by every
//! option-bearing table directive, not just the two that spell their rows out
//! as data — [`table`] needs them too, and produces no `Directive::DataTable`
//! at all.
//!
//! [`filter_option`] is shared in the same spirit but for a narrower reason:
//! the two directives that ask the entity graph a question — [`entity_table`]
//! and [`entity_flow`] — must select the same entities from the same
//! expression and refuse the same ones at the same column, so there is one
//! reader for both and only the diagnostic code differs.
//!
//! [`include`], [`if_builder`] and [`needimport`] are the three *splicing*
//! directives: alone among the body-bearing ones they contribute several nodes
//! to the enclosing block instead of wrapping them in one, so a heading,
//! target or `.. toctree::` written inside one belongs to the document itself
//! — and an entity [`needimport`] reads out of a `needs.json` is an entity of
//! the document, not something nested inside a directive. Every directive is
//! interpreted into a `Vec<Node>`, so they need no dispatch of their own —
//! only [`invocation`]'s `spliced_content`, which keeps the titles allowed where
//! the directive stands.
//!
//! [`error_node`] is the other shared-on-purpose module: it owns the two nodes
//! a directive degrades to when it cannot become itself — an unrecognized name
//! and a recognized name with content this build cannot accept — so that every
//! such failure reports its diagnostic and keeps its source in one place.
//!
//! [`options`] sits one level more general still: reading the options written
//! and diagnosing unclaimed options is common to *every*
//! directive, tables included, so it is named for what it does rather than
//! for the first construct that needed it ([`math`] reads its
//! `:label:`/`:nowrap:`/`:class:` off the same scan).

mod admonitions;
pub(crate) use admonitions::folded_by_class;
pub(crate) use classes::read_class_names;
mod body;
mod button_link;
mod chart_options;
mod classes;
mod code_block;
pub(crate) use code_block::{Clip, emphasized_lines};
mod conflicting_options;
mod contents;
mod data_table;
mod default_role;
mod dispatch;
mod doctest;
mod domains;
mod dropdown;
mod entity;
mod entity_bar;
mod entity_fields;
mod entity_flow;
mod entity_pie;
mod entity_section;
mod entity_sequence;
mod entity_spec;
mod entity_table;
mod entity_update;
mod error_node;
mod fence_block;
mod filter_option;
mod glossary;
mod grid;
mod if_builder;
mod image;
mod include;
pub(crate) mod index_directive;
mod inline_text;
mod invocation;
mod markup_example;
mod math;
mod mistyped;
mod needimport;
mod needservice;
mod option_value;
mod options;
mod placed_text;
mod role;
mod rst_block;
mod rst_example;
mod rubric;
mod scope;
mod sectnum;
mod shape;
mod spec;
mod substitution;
mod table;
mod table_options;
mod table_widths;
mod targets_above;
mod toctree;
mod uml;

pub use dispatch::directive_spelling;
pub use entity_spec::EntitySpec;
pub(super) use fence_block::{
    FenceMarker, parse_fence_blocks, parse_fence_directive, read_bare_fence_marker,
    read_fence_marker,
};
// An RST comment is the same `.. ` explicit-markup construct as a directive,
// and its body ends by exactly the same rule.
pub(super) use button_link::nested_reference_diagnostic;
pub(crate) use math::split_equations;
pub(super) use rst_block::{collect_directive_body, opens_directive, try_parse_directive};
pub use spec::{
    Arguments, ContentRule, DirectiveSpec, OptionSet, OptionSpec, OptionSupport, OptionValue,
    RelationTargets, directive_spec, directive_specs, domain_directive_specs,
    is_builtin_directive_name, substitution_directive_spec,
};
pub(super) use substitution::normalized_substitution_name;
