//! The Markdown grammar: text to a syntax tree with source positions.
//!
//! The crate knows how Markdown is written, not what it means to rinx: a fence
//! has an info string and content, whatever its name says. It does no I/O and
//! knows no other crate of rinx. `docs/decisions/054-myst-markdown.md` says why
//! Markdown gets a tree while reStructuredText is parsed into the AST directly.
//!
//! The rules are ported from markdown-it-py 4.4 and mdit-py-plugins 0.8 and
//! keep their names and order, so that each can be compared with its original.
//! Where one deviates, a comment says why. `LICENSE-markdown-it` has the
//! notices.
//!
//! [`Options`] say whether `CommonMark` alone is read or `MyST` as well, and each
//! [`Feature`] of either can be turned on and off by itself.
//!
//! # Guarantees
//!
//! [`parse`] reads the blocks of a document, and [`parse_inline`] the markup
//! within the text of one. That takes two steps because a link may stand above
//! its definition. Both accept any text, never panic, and take time linear in
//! its length. The trees nest no deeper than [`Options::nesting_left`] says,
//! but for an image, which may stand one level below that.
//!
//! # Positions
//!
//! Lines and columns count from 0, and columns are characters of the line as
//! written, a tab being one. Those of `rinx_ast` count from 1, so the types
//! here are called [`ZeroBasedPosition`] and [`ZeroBasedSpan`]. Text a block
//! holds is a [`Text`]: slices of the source, each knowing where it stands.

mod attributes;
mod blocks;
mod characters;
mod definitions;
mod html_syntax;
mod html_tokens;
mod inline_tree;
mod inlines;
mod link_syntax;
mod linkify;
mod normalize;
mod options;
mod punycode;
mod text;
mod tree;
mod unescape;
mod url;

pub use attributes::{Attribute, AttributeName};
pub use blocks::parse;
pub use definitions::{LinkDefinition, LinkDefinitions, LinkLabel, LinkTitle};
pub use html_tokens::{HtmlAttribute, HtmlTag, HtmlToken, html_tokens, leading_html_tokens};
pub use inline_tree::{
    Autolink, AutolinkKind, Code, Inline, InlineKind, InlineMath, Inlines, Link, LinkDestination,
    LinkTarget, ReferenceForm, Role, SpanOfText,
};
pub use inlines::parse_inline;
pub use normalize::normalize;
pub use options::{Feature, Options, SubstitutionDelimiters, Syntax};
pub use text::{Slice, Text, TextLine, TextPositions, ZeroBasedPosition, ZeroBasedSpan};
pub use tree::{
    Alert, AlertKind, Alignment, Block, BlockKind, Bullet, DefinedTerm, Definition, DefinitionList,
    Delimiter, Document, Environment, Fence, FenceCharacter, Footnote, FrontMatter, HeadingLevel,
    List, ListItem, ListKind, MathBlock, Table, TableRow, Task,
};
pub use unescape::unescape_all;
pub use url::{normalize_link, normalize_link_text};
