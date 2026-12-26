//! The small YAML subset the options of a fence are written in: a port of
//! MyST-Parser's `options.py`, itself taken from `PyYAML`'s scanner.
//!
//! Keys and values are strings, plain, quoted or as a block (`|`, `>`), with
//! comments and blank lines between them. [`tokens`] splits a text into them
//! and says where each piece of a value stands ([`value`]), however far the
//! folding and the escapes of YAML have moved it.
//!
//! Lines end with `\n` alone, as everywhere in a Markdown text, and not at the
//! rarer characters YAML also takes for a line ending.

mod block_scalar;
mod quoted;
mod stream;
mod tokens;
mod value;

pub(super) use stream::YamlLine;
pub(super) use tokens::{YamlOption, read_options};
