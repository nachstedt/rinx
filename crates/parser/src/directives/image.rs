//! The two image directives, `.. image::` and `.. figure::`.
//!
//! [`options`] holds the nine options they share, layered on the
//! generic `:name: value` scan the way `directives::table_options` layers the
//! table directives' shared five. [`image_directive`] and [`figure`] then add
//! what is particular to each: an `.. image::` is an argument and nothing
//! else, while a `.. figure::` adds two options of its own and a body that
//! splits into a caption and a legend.

mod figure;
mod image_directive;
mod options;

pub(super) use figure::{FIGURE_SPEC, interpret_figure};
pub(super) use image_directive::{IMAGE_SPEC, image_uri, interpret_image, report_option_conflicts};
// Reused by `super::substitution` to parse a `.. |name| image::` definition
// with the same option vocabulary, its `:align:` taking the vertical values
// too and its `:name:` refused.
pub(super) use options::{SubstitutionImageOption, parse_substitution_image_options};
