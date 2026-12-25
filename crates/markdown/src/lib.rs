//! The Markdown grammar: text to a syntax tree with source positions.
//!
//! The crate knows how Markdown is written, not what it means to rinx: a fence
//! has an info string and content, whatever its name says. It does no I/O and
//! knows no other crate of rinx. `docs/decisions/054-myst-markdown.md` says why
//! Markdown gets a tree while reStructuredText is parsed into the AST directly.
//!
//! The rules are ported from markdown-it-py 4.4 and keep its names and order,
//! so that each can be compared with its original. Where one deviates, a
//! comment says why. `LICENSE-markdown-it` has the notices.
//!
//! # Guarantees
//!
//! [`parse`] accepts any text: it never panics, nests no deeper than
//! [`Options::nesting_left`] says, and takes time linear in the text's length.
//!
//! # Positions
//!
//! Lines and columns count from 0, and columns are characters of the line as
//! written, a tab being one. Those of `rinx_ast` count from 1, so the types
//! here are called [`ZeroBasedPosition`] and [`ZeroBasedSpan`]. Text a block
//! holds is a [`Text`]: slices of the source, each knowing where it stands.

mod blocks;
mod characters;
mod definitions;
mod link_syntax;
mod normalize;
mod text;
mod tree;
mod unescape;

pub use blocks::{Options, parse};
pub use definitions::{LinkDefinition, LinkDefinitions, LinkLabel, LinkTitle};
pub use normalize::normalize;
pub use text::{Slice, Text, TextLine, TextPositions, ZeroBasedPosition, ZeroBasedSpan};
pub use tree::{
    Block, BlockKind, Bullet, Delimiter, Document, Fence, FenceCharacter, HeadingLevel, List,
    ListItem, ListKind,
};
