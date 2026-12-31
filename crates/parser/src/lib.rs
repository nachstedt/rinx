//! The parser module converts RST or `MyST` Markdown text into an Abstract Syntax
//! Tree (Document).

pub(crate) mod blocks;
pub(crate) mod column_line;
pub(crate) mod context;
pub(crate) mod default_role;
pub(crate) mod diagnostics;
pub(crate) mod directives;
pub(crate) mod document_head;
pub(crate) mod document_roles;
mod embedded_text;
pub(crate) mod entity_schema;
pub(crate) mod example_pair;
pub(crate) mod expansion_budget;
pub(crate) mod explicit_title;
pub(crate) mod front_matter;
pub(crate) mod headings;
pub(crate) mod include_stack;
pub(crate) mod indent;
pub(crate) mod inline;
pub(crate) mod line_shifts;
pub(crate) mod markdown_inclusion;
pub(crate) mod myst;
pub(crate) mod nesting;
mod parser_config;
mod read_files;
pub(crate) mod section_levels;
pub(crate) mod source_text;
pub(crate) mod syntax_recorder;
pub(crate) mod tab_expansion;
pub(crate) mod templating;
pub(crate) mod transitions;
pub(crate) mod vertical_whitespace;
pub(crate) mod width;

pub use blocks::{Parsed, PrefixParse, parse, parse_prefix, target_destination_start};
#[cfg(test)]
pub(crate) use blocks::{parse_document, parse_placed, placed_heading, unplaced, unplaced_node};
pub use context::{LoadedFile, ParseCtx, ParseFileLoader, RejectParseFiles, SplicedText};
pub use default_role::{DefaultRole, UnknownRole};
pub use directives::{
    Arguments, ContentRule, DirectiveSpec, EntitySpec, OptionSet, OptionSpec, OptionSupport,
    OptionValue, RelationTargets, directive_spec, directive_specs, directive_spelling,
    domain_directive_specs, is_builtin_directive_name, substitution_directive_spec,
};
pub use document_roles::{DefinedRole, RolesInForce};
pub use entity_schema::load_entity_schema;
pub use explicit_title::role_target_range;
pub use indent::{indent_columns, strip_common_indent};
pub use inline::{
    ExternalPrefix, RoleSpec, can_precede_inline_markup, is_fixed_role_name, read_role, role_specs,
    unsupported_role_names,
};
pub use myst::{SlugPreset, front_matter_lines, front_matter_substitutions, written_link_target};
pub use parser_config::{
    AnchorDepth, Checkboxes, Fault as MystFault, IgnoredRoleFault, IgnoredRoles,
    InvalidIgnoredRole, MystConfig, MystTable, ParserConfig, Setting as MystSetting,
    SettingValue as MystSettingValue, is_refused_myst_default, load_parser_config,
    myst_setting_names, page_myst_setting_items, page_myst_setting_names, page_myst_setting_values,
    read_myst_settings, refused_myst_setting_names,
};
pub use source_text::{source_text, without_byte_order_mark};
pub use templating::rendered_source;
