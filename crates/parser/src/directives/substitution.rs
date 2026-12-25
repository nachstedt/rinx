//! Substitution definitions — `.. |name| replace::`/`unicode::`/`image::` in
//! reStructuredText, read there by `super::rst_block`: [`definition`] makes the
//! substitution of the embedded directive's invocation, [`unicode`] being one
//! kind of it.

mod definition;
#[cfg(test)]
pub(super) mod test_support;
mod unicode;

pub(crate) use definition::normalized_substitution_name;
pub(super) use definition::{EmbeddableDirective, SUBSTITUTION_IMAGE_SPEC, interpret_definition};
