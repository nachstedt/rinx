use serde::{Deserialize, Serialize};

use unicode_normalization::UnicodeNormalization;

use crate::block_id::BlockId;
use crate::inline_node::{InlineNode, inline_plain_text};
use crate::node::Node;
use crate::term_name::TermName;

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
    /// finds it and from which its anchor is made
    /// ([`crate::DocumentAnchors::term`]).
    ///
    /// Not derivable from [`Self::text`], since Sphinx takes it before
    /// substitutions and smart typography: `|name|` is called `name`.
    pub name: TermName,
    /// The term as shown, its index key (`term : key`) stripped.
    pub text: Vec<InlineNode>,
    /// The index key (`term : key`): the heading of the general index the
    /// term is filed under, instead of its first letter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
    pub fn unplaced(name: &str) -> Self {
        Self {
            text: vec![InlineNode::Text(name.to_string())],
            name: TermName::new(name),
            index_key: None,
            block: None,
        }
    }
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
                    name: TermName::new("x"),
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

    #[test]
    fn test_glossary_term_writes_its_index_key_only_when_it_has_one() {
        // Given
        let plain = GlossaryTerm::unplaced("foo");
        let keyed = GlossaryTerm {
            index_key: Some("F".to_string()),
            ..plain.clone()
        };
        for (term, written) in [(plain, false), (keyed, true)] {
            // When
            let json = serde_json::to_string(&term).unwrap();
            let loaded: GlossaryTerm = serde_json::from_str(&json).unwrap();

            // Then
            assert_eq!(json.contains("index_key"), written, "{json}");
            assert_eq!(loaded, term);
        }
    }
}
