//! Choosing which part of a file a directive splices in.
//!
//! `.. include::` and `.. literalinclude::` both read a whole file and then
//! keep a part of it, and they share the names `:start-after:` and
//! `:end-before:`. What those do is not the same, so each has a type of its
//! own:
//!
//! - [`clip`] — docutils' `.. include::` cuts the file's *text*: at a line
//!   index first, then at the very characters of a marker.
//! - [`lines`] — Sphinx's `.. literalinclude::` keeps whole *lines*: those
//!   between two markers first, then the ones `:lines:` picks out of them.
//!
//! In both, a start marker is applied before its end marker is searched, so
//! the end marker is found below the start marker however often it is written
//! above it.
//!
//! Every way of selecting nothing is diagnosed ([`report`]) rather than
//! yielding an empty block. A `:start-after:` whose text was never found is a
//! typo in the document nine times out of ten, and a directive that answered
//! it with silence would leave the author looking at a page with a section
//! quietly missing.

mod clip;
mod encoding;
mod lines;
mod report;
#[cfg(test)]
mod test_support;

pub(crate) use clip::Clip;
pub(in crate::directives) use clip::ClippedText;
pub(in crate::directives) use encoding::check_encoding;
pub(in crate::directives) use lines::LineSelection;
