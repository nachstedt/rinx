//! `.. include::` — splicing another file's text into this one.
//!
//! The only directive that yields *several* nodes, and that is the whole point
//! of it: an include is a source-level transclusion, not a container. Sections,
//! hyperlink targets, `.. toctree::` entries and index entries inside the
//! included file belong to the *including* document, exactly as if the author
//! had typed them. Wrapping the result in a node of its own would break every
//! one of those — section nesting first.
//!
//! That is also why inclusion happens here, while parsing, rather than being
//! left as a marker for a later phase to resolve. By the time the `.ast` is
//! written there is nothing left to say that the text came from elsewhere,
//! save the [`Span::file`](rinx_ast::Span::file) every node inside it
//! carries — which is what lets a diagnostic name the fragment rather than the
//! document, at parse time and at render time alike.
//!
//! The cost is that there is no cache firewall: an included file's bytes are
//! genuinely part of the including document, so editing it must re-parse and
//! re-render every page that includes it. That is correct rather than a gap.

mod fragment;
mod interpret;
mod options;
mod parser_name;

#[cfg(test)]
mod embedded_section_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod markdown_option_tests;
#[cfg(test)]
mod repetition_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod shown_file_tests;
#[cfg(test)]
mod splice_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod transition_tests;
#[cfg(test)]
mod whitespace_tests;

pub(in crate::directives) use interpret::{SPEC, interpret_include};
