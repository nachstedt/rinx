//! Code blocks: the directives that present a run of text verbatim, with
//! presentation options around it.
//!
//! The modules are split by the question each answers about a block:
//!
//! - [`block`] — the two directives that write one inline, `.. code-block::`
//!   and `.. code::`, and the lowering they share.
//! - [`options`] — the option vocabulary all of them draw on, and the
//!   `CodeBlockOptions` a parse accumulates into.
//! - [`dedent`] — `:dedent:`, a source transform applied while parsing.
//! - [`emphasize`] — `:emphasize-lines:`, validated against the block's own
//!   line count.
//! - [`line_range`] — one entry of the line lists `:lines:` and
//!   `:emphasize-lines:` share.
//! - [`selection`] — which part of a named file `.. include::` and
//!   `.. literalinclude::` splice in.
//! - [`highlight`] — `.. highlight::`, which sets what a block with no
//!   language of its own inherits.
//!
//! [`test_support`] holds the fixtures their test modules drive the parsers
//! through.

mod block;
mod dedent;
mod diff;
mod emphasize;
mod highlight;
mod line_range;
mod literal_include;
mod options;
mod selection;
#[cfg(test)]
mod test_support;

pub(in crate::directives) use block::{CODE_BLOCK_SPEC, CODE_SPEC, interpret_code_block};
pub(in crate::directives) use dedent::{Dedent, apply_dedent};
pub(crate) use emphasize::emphasized_lines;
pub(in crate::directives) use emphasize::resolve_emphasize_lines;
pub(in crate::directives) use highlight::{HIGHLIGHT_SPEC, interpret_highlight};
pub(in crate::directives) use literal_include::{LITERAL_INCLUDE_SPEC, interpret_literal_include};
pub(in crate::directives) use options::LineNumbering;
pub(crate) use selection::Clip;
pub(in crate::directives) use selection::{ClippedText, check_encoding};
