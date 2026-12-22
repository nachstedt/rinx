//! `.. |name| replace::`/`unicode::`/`image::` — substitution definitions:
//! [`marker`] splits one into its name and the directive it embeds,
//! [`definition`] reads that directive, [`unicode`] being one kind of it.

mod definition;
mod marker;
#[cfg(test)]
mod test_support;
mod unicode;

pub(super) use definition::{SUBSTITUTION_IMAGE_SPEC, try_parse_substitution_definition};
pub(crate) use marker::normalized_substitution_name;
pub(super) use marker::opens_substitution_definition;
