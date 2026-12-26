//! Reading the markup within a block's text (markdown-it's `parser_inline`
//! and `rules_inline`).
//!
//! It takes three passes, each linear in the length of the text:
//!
//! 1. `tokenize` reads the text from start to end into a flat list of tokens.
//!    Every rule but the one for brackets decides at once. `link` keeps the
//!    open brackets on a stack and turns a pair into a link at the closing one.
//!    A `[^` that proves to start no link is read again, as a footnote; no
//!    piece of the text is read more than a few times for that. Nor is an
//!    address without brackets, which `linkify` reads again within a link.
//! 2. `emphasis` pairs the `*`, `_` and `~` left over, within each link by itself.
//! 3. `build` makes the tree, with the place of each node. Whatever is left as
//!    text goes through `text_pieces`, which finds addresses and signs in it.
//!
//! `smartquotes` then goes over the tree, as a quote may have its other half
//! behind any markup.

mod attributes;
mod autolink;
mod backticks;
mod balance_pairs;
mod build;
mod emphasis;
mod entity;
mod escape;
mod footnote_ref;
mod gfm_autolink;
mod html_inline;
mod link;
mod linkify;
mod math_inline;
mod myst_role;
mod newline;
mod replacements;
mod smartquotes;
mod state;
mod strikethrough;
mod substitution;
#[cfg(test)]
mod test_support;
mod text_pieces;
mod tokenize;

pub use tokenize::parse_inline;
