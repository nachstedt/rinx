use serde::{Deserialize, Serialize};

use unicode_normalization::UnicodeNormalization;

use crate::block_id::BlockId;
use crate::inline_node::{InlineNode, inline_plain_text};
use crate::node::Node;

/// A single entry in a `.. glossary::` directive.
///
/// Each entry groups one or more terms (all sharing the same definition)
/// together with the parsed definition body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryEntry {
    /// One or more terms that share this definition.
    pub terms: Vec<GlossaryTerm>,
    /// The definition body, parsed as block-level RST nodes.
    pub definition: Vec<Node>,
}

impl GlossaryEntry {
    /// What `:sorted:` orders the entries by: the first term as shown,
    /// lowercased and decomposed, so an accented letter follows its base.
    ///
    /// Sphinx sorts before smart typography, so its dashes, ellipses and
    /// quotes are spelled out again: `a -- b` precedes `a b`, though a dash
    /// follows every letter.
    #[must_use]
    pub fn sort_key(&self) -> String {
        let shown = self
            .terms
            .first()
            .map(|term| inline_plain_text(&term.text))
            .unwrap_or_default();
        shown
            .replace('\u{2014}', "---")
            .replace('\u{2013}', "--")
            .replace('\u{2026}', "...")
            .replace(['\u{2018}', '\u{2019}'], "'")
            .replace(['\u{201C}', '\u{201D}'], "\"")
            .to_lowercase()
            .nfd()
            .collect()
    }
}

/// One term of a [`GlossaryEntry`], with the line it was written on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryTerm {
    /// What the term is called: its text without markup, by which `:term:`
    /// finds it and from which its anchor is made.
    ///
    /// Not derivable from [`Self::text`], since Sphinx takes it before
    /// substitutions and smart typography: `|name|` is called `name`.
    pub name: String,
    /// The term as shown, its index key (`term : key`) stripped.
    pub text: Vec<InlineNode>,
    /// The index key (`term : key`): the heading of the general index the
    /// term is filed under, instead of its first letter.
    pub index_key: Option<String>,
    /// The term's line, which a `:term:` reference's definition is, as the
    /// parse's source map records it (`docs/decisions/045-definition-spans.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<BlockId>,
}

impl GlossaryTerm {
    /// A term written nowhere in particular — a fixture's, or one whose
    /// position is not known.
    #[must_use]
    pub fn unplaced(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            text: vec![InlineNode::Text(name.clone())],
            name,
            index_key: None,
            block: None,
        }
    }
}

/// Generates the HTML anchor `id` for a glossary term.
///
/// Lowercases the term and replaces runs of whitespace with hyphens,
/// then prepends `"term-"`. This is consistent with Sphinx's HTML output.
///
/// # Examples
///
/// ```
/// use rinx_ast::term_id;
/// assert_eq!(term_id("Environment Variable"), "term-environment-variable");
/// assert_eq!(term_id("python"), "term-python");
/// ```
#[must_use]
pub fn term_id(term: &str) -> String {
    let normalized = term
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    format!("term-{normalized}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_key_folds_the_first_term_as_shown() {
        // Given
        let entry = GlossaryEntry {
            terms: vec![
                GlossaryTerm {
                    name: "x".to_string(),
                    text: vec![
                        InlineNode::Emphasis("É".to_string()),
                        InlineNode::Text(
                            " \u{2013} B\u{2026} \u{201C}it\u{2019}s\u{201D}".to_string(),
                        ),
                    ],
                    index_key: None,
                    block: None,
                },
                GlossaryTerm::unplaced("a"),
            ],
            definition: vec![],
        };

        // When / Then
        assert_eq!(entry.sort_key(), "e\u{301} -- b... \"it's\"");
    }

    #[test]
    fn test_term_id_single_word() {
        // Given
        let term = "python";

        // When
        let id = term_id(term);

        // Then
        assert_eq!(id, "term-python");
    }

    #[test]
    fn test_term_id_multi_word_joins_with_hyphens() {
        // Given
        let term = "Environment Variable";

        // When
        let id = term_id(term);

        // Then
        assert_eq!(id, "term-environment-variable");
    }

    #[test]
    fn test_term_id_normalizes_to_lowercase() {
        // Given
        let term = "MY TERM";

        // When
        let id = term_id(term);

        // Then
        assert_eq!(id, "term-my-term");
    }

    #[test]
    fn test_term_id_collapses_extra_whitespace() {
        // Given
        let term = "  term   with   spaces  ";

        // When
        let id = term_id(term);

        // Then
        assert_eq!(id, "term-term-with-spaces");
    }

    #[test]
    fn test_glossary_entry_serialization_roundtrip() {
        // Given
        let entry = GlossaryEntry {
            terms: vec![GlossaryTerm::unplaced("foo"), GlossaryTerm::unplaced("bar")],
            definition: vec![Node::paragraph(vec![InlineNode::Text(
                "A definition.".to_string(),
            )])],
        };

        // When
        let json = serde_json::to_string(&entry).expect("Failed to serialize");
        let deserialized: GlossaryEntry =
            serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(entry, deserialized);
    }
}
