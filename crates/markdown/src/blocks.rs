//! Reading a text's blocks (markdown-it's `parser_block` and `rules_block`).

mod blockquote;
mod code;
mod fence;
mod heading;
mod hr;
mod html_block;
mod lheading;
mod line_marks;
mod list;
mod paragraph;
mod quoted_lines;
mod reference;
mod rule;
mod state;
#[cfg(test)]
mod test_support;
mod tokenize;

pub use tokenize::{Options, parse};
