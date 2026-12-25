//! Directives as `MyST` writes them: from a fence whose info string is
//! `{name} argument` to a `DirectiveInvocation`.
//!
//! [`marker`] splits the opening line, [`reader`] the lines below it as
//! MyST-Parser's `parse_directive_text` does, with the options read by
//! [`options`] and [`yaml`], and [`parse`] has the result interpreted. What a
//! name means and what becomes of the invocation is `super::dispatch`'s
//! business, as for `super::rst_block`.

mod marker;
mod options;
mod parse;
mod reader;
mod yaml;

pub(crate) use marker::{FenceMarker, read_fence_marker};
pub(crate) use parse::{parse_fence_blocks, parse_fence_directive};

#[cfg(test)]
mod fixture_tests;
