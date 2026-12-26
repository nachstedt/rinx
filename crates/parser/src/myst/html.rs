//! Raw HTML that means what Markdown can say: an `<img>`, and a
//! `<div class="admonition">` (MyST-Parser's `html_to_nodes`).

mod elements;
#[cfg(test)]
mod fixture_tests;
mod lowering;
#[cfg(test)]
mod pipeline_tests;
