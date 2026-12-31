//! Completing in Markdown: where the cursor is, and how what is chosen there is
//! written. The items come from the sources reStructuredText has.
//!
//! What is being typed is unfinished, so no parse shows it. But what it would be
//! is the parser's to say: [`opening`] lists what the characters before the
//! cursor may open, each with the line that finishes it, and a parse of the
//! text around it with that line in place says whether it is that. So nothing is
//! offered in code, math or a comment, nor for an extension that is off, and
//! quotes, lists and nested directives need no rule of their own.
//! [`option_line`] does the same for a directive's options.
//!
//! [`fences`] reads the fences around the cursor off the document's latest
//! parse, [`destination`] what a link names, and [`front_matter`] the keys at
//! the top of the page.

mod destination;
mod fences;
mod front_matter;
mod opening;
mod option_line;
mod small_items;

pub use destination::{Destination, DestinationContext, is_readable_name, written_destination};
pub use fences::{embedded_rst, is_fence_closed, longer_fences_around};
pub use front_matter::{front_matter_at, front_matter_items};
pub use opening::{
    Opened, ProbedLink, line_without_closers, longest_backtick_run, openings, probed_link,
};
pub use option_line::{identity_line, option_line, written_value};
pub use small_items::{language_items, markdown_role_insertion, scheme_items, substitution_items};
