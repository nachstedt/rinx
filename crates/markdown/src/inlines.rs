//! Reading the markup within a block's text (markdown-it's `parser_inline`
//! and `rules_inline`).
//!
//! It takes three passes, each linear in the length of the text:
//!
//! 1. `tokenize` reads the text from start to end into a flat list of tokens.
//!    Every rule but the one for brackets decides at once. `link` keeps the
//!    open brackets on a stack and turns a pair into a link at the closing one.
//! 2. `emphasis` pairs the `*` and `_` left over, within each link by itself.
//! 3. `build` makes the tree, with the place of each node.

mod autolink;
mod backticks;
mod balance_pairs;
mod build;
mod emphasis;
mod entity;
mod escape;
mod html_inline;
mod link;
mod newline;
mod state;
#[cfg(test)]
mod test_support;
mod tokenize;

pub use tokenize::parse_inline;
