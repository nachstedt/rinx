//! Reading a text's blocks (markdown-it's `parser_block` and
//! `rules_block`, and plugins of mdit-py-plugins).

mod amsmath;
mod attributes;
mod block_break;
mod blockquote;
mod code;
mod deflist;
mod fence;
mod footnote_def;
mod front_matter;
mod heading;
mod hr;
mod html_block;
mod lheading;
mod line_comment;
mod line_marks;
mod list;
mod math_block;
mod paragraph;
mod quoted_lines;
mod reference;
mod rule;
mod state;
mod substitution;
mod table;
mod target;
mod task;
#[cfg(test)]
mod test_support;
mod tokenize;

pub use tokenize::parse;
