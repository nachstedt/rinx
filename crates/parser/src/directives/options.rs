//! The options any directive may open its block with, and the diagnostics for
//! those nobody claimed.
//!
//! Nothing here knows how an option is *written*: the reader of the syntax
//! (`super::rst_block`) splits the options off a block into [`OptionLine`]s,
//! each saying where its name and value stand. Nor does anything know what a
//! particular option *means*: a directive declares its options with
//! [`directive_options!`] and reads them through [`classify_options`], which
//! reports what the directive does not take. [`super::table_options`] layers
//! the five presentation options the table directives share on top of this.

mod classify;
mod declare;
mod line;
mod value;

#[cfg(test)]
pub(in crate::directives) use classify::read_quietly;
pub(in crate::directives) use classify::{classify_options, report_unknown_options};
pub(in crate::directives) use declare::{DirectiveOptions, OptionRead, directive_options};
pub(in crate::directives) use line::{
    OptionLine, ValueJump, ValueLine, kept_value_lines, record_option_names,
};
pub(in crate::directives) use value::{choice_names, parse_percentage, uri_argument};
