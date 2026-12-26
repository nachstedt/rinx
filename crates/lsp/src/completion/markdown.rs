//! Completing in Markdown: where the cursor is, and how what is chosen there is
//! written. The items come from the sources reStructuredText has.
//!
//! What is being typed is unfinished, so no parse shows it. But what it would be
//! is the parser's to say: [`opening`] lists what the characters before the
//! cursor may open, each with the line that finishes it, and a parse of the
//! text above with that line in place says whether it is that. So nothing is
//! offered in code, math or a comment, nor for an extension that is off, and
//! quotes, lists and nested directives need no rule of their own.
//! [`option_line`] does the same for a directive's options.
//!
//! [`fences`] reads the fences around the cursor off the document's latest
//! parse.

mod fences;
mod opening;
mod option_line;

pub use fences::{embedded_rst, is_fence_closed, longer_fences_around};
pub use opening::{Opened, openings};
pub use option_line::option_line;
