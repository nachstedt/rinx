//! A Markdown link to something of this project or of another site's
//! inventory.
//!
//! The parser says only what kind of thing the destination names. Whether there
//! is such a page, file or label is a fact about the whole project, which would
//! make an `.ast` depend on other files.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::advisory_title::AdvisoryTitle;
use crate::container_content;
use crate::inline_node::InlineNode;
use crate::inventory_filter::InventoryFilter;
use crate::span::Span;

/// A link that Markdown writes to a name, a page, a file or an inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownLink {
    /// What the author wrote as the link's text. When that is nothing, the link
    /// shows the title of what it reaches, which only the index knows.
    #[serde(with = "container_content")]
    pub text: Vec<InlineNode>,
    pub target: MarkdownTarget,
    /// What a browser shows above the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<AdvisoryTitle>,
    /// The classes of the `<a>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// What the destination of a [`MarkdownLink`] names, without percent-encoding.
///
/// Its [`Display`](fmt::Display) form is the destination without the `project:`
/// or `path:` that chose the kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkdownTarget {
    /// `#name` or `project:#name`: a label, a heading's slug or an id.
    Name(String),
    /// `project:page.md#name`: a document by its path, and a place in it.
    Document(FragmentedPath),
    /// `page.md#name`, `notes.txt` or `label`: a document, a file or a name,
    /// whichever there is.
    Path(FragmentedPath),
    /// `path:notes.txt`: a file to download.
    File(String),
    /// `inv:key:domain:type#name`: what a listing of an inventory names.
    Inventory(InventoryFilter),
}

/// A path as a link writes it, with what follows its first `#`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FragmentedPath {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
}

impl FragmentedPath {
    /// The path and the fragment that `written` holds.
    #[must_use]
    pub fn new(written: &str) -> Self {
        let (path, fragment) = match written.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment.to_string())),
            None => (written, None),
        };
        Self {
            path: path.to_string(),
            fragment,
        }
    }
}

impl fmt::Display for FragmentedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.path)?;
        self.fragment
            .as_ref()
            .map_or(Ok(()), |fragment| write!(f, "#{fragment}"))
    }
}

impl MarkdownTarget {
    /// A target of the same kind that names `written` instead: what an editor
    /// asks about each thing it might complete a link with. It is written as the
    /// [`Display`](fmt::Display) form has it, for a name without its `#`.
    #[must_use]
    pub fn naming(&self, written: &str) -> Self {
        match self {
            Self::Name(_) => Self::Name(written.to_string()),
            Self::Document(_) => Self::Document(FragmentedPath::new(written)),
            Self::Path(_) => Self::Path(FragmentedPath::new(written)),
            Self::File(_) => Self::File(written.to_string()),
            Self::Inventory(_) => {
                let filter = written.strip_prefix("inv:").unwrap_or(written);
                let (parts, name) = filter.split_once('#').unwrap_or((filter, ""));
                Self::Inventory(InventoryFilter::new(parts, name))
            }
        }
    }
}

impl fmt::Display for MarkdownTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => write!(f, "#{name}"),
            Self::Document(path) | Self::Path(path) => path.fmt(f),
            Self::File(path) => f.write_str(path),
            Self::Inventory(filter) => filter.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fragmented_path_splits_at_the_first_hash() {
        // Given
        let cases = [
            ("page.md", "page.md", None),
            ("page.md#a#b", "page.md", Some("a#b")),
            ("page.md#", "page.md", Some("")),
            ("", "", None),
        ];

        for (written, path, fragment) in cases {
            // When
            let split = FragmentedPath::new(written);

            // Then
            assert_eq!(split.path, path);
            assert_eq!(split.fragment.as_deref(), fragment);
            assert_eq!(split.to_string(), written);
        }
    }

    #[test]
    fn test_a_target_is_shown_as_its_destination() {
        // Given
        let cases = [
            (MarkdownTarget::Name("a b".to_string()), "#a b"),
            (
                MarkdownTarget::Document(FragmentedPath::new("a.md#b")),
                "a.md#b",
            ),
            (MarkdownTarget::Path(FragmentedPath::new("label")), "label"),
            (MarkdownTarget::File("a.txt".to_string()), "a.txt"),
            (
                MarkdownTarget::Inventory(InventoryFilter::new("py", "f*")),
                "inv:py#f*",
            ),
        ];

        // When / Then
        for (target, shown) in cases {
            assert_eq!(target.to_string(), shown);
        }
    }

    #[test]
    fn test_naming_keeps_the_kind_and_reads_the_rest() {
        // Given
        let path = FragmentedPath::new;
        let cases = [
            (MarkdownTarget::Name("a".to_string()), "b c"),
            (MarkdownTarget::Document(path("a.md")), "b.md#c"),
            (MarkdownTarget::Path(path("a.md#b")), "c.md"),
            (MarkdownTarget::File("a.txt".to_string()), "b.txt"),
            (
                MarkdownTarget::Inventory(InventoryFilter::new("", "a")),
                "inv:py:std:label#b",
            ),
        ];

        for (target, written) in cases {
            // When
            let named = target.naming(written);

            // Then
            assert_eq!(named.to_string().trim_start_matches('#'), written);
            assert_eq!(
                std::mem::discriminant(&named),
                std::mem::discriminant(&target)
            );
        }
    }

    #[test]
    fn test_a_link_keeps_only_what_was_written() {
        // Given
        let link = MarkdownLink {
            text: Vec::new(),
            target: MarkdownTarget::Path(FragmentedPath::new("a.md")),
            title: None,
            span: None,
            classes: Vec::new(),
        };

        // When
        let json = serde_json::to_string(&link).unwrap();

        // Then
        assert_eq!(json, r#"{"text":[],"target":{"path":{"path":"a.md"}}}"#);
        assert_eq!(serde_json::from_str::<MarkdownLink>(&json).unwrap(), link);
    }
}
