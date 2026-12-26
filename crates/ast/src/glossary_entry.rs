use std::borrow::Cow;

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
    /// What `:sorted:` orders the entries by: the first term, lowercased and
    /// decomposed, so an accented letter follows its base.
    ///
    /// Sphinx sorts before smart typography, as it names terms: `a -- b`
    /// precedes `a b`, though a dash follows every letter. So a term counts by
    /// its name, unless it is [`GlossaryTerm::sorted_as_shown`]. The dashes,
    /// ellipses and quotes typography made in such a term do count as shown,
    /// unlike in Sphinx.
    #[must_use]
    pub fn sort_key(&self) -> String {
        let text = match self.terms.first() {
            Some(term) if term.sorted_as_shown => Cow::Owned(inline_plain_text(&term.text)),
            Some(term) => Cow::Borrowed(term.name.as_str()),
            None => Cow::Borrowed(""),
        };
        text.to_lowercase().nfd().collect()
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
    /// Whether a `:sorted:` glossary orders the term by [`Self::text`] rather
    /// than by [`Self::name`], which says something else than the author
    /// wrote: it calls a substitution by its name, not its content, and makes
    /// one space of several or of a non-breaking one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sorted_as_shown: bool,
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
            sorted_as_shown: false,
            index_key: None,
            block: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_key_folds_the_first_term() {
        // Given — a term shown as something else than it is called
        let named = GlossaryTerm {
            text: vec![
                InlineNode::Emphasis(vec![InlineNode::Text("Ü".to_string())]),
                InlineNode::Text(" – x".to_string()),
            ],
            ..GlossaryTerm::unplaced("É -- B… “it's”")
        };
        let shown = GlossaryTerm {
            sorted_as_shown: true,
            ..named.clone()
        };
        for (terms, key) in [
            (
                vec![named, GlossaryTerm::unplaced("a")],
                "e\u{301} -- b… “it's”",
            ),
            (vec![shown], "u\u{308} – x"),
            (vec![], ""),
        ] {
            let entry = GlossaryEntry {
                terms,
                definition: vec![],
            };

            // When / Then
            assert_eq!(entry.sort_key(), key);
        }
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
    fn test_glossary_term_writes_what_few_terms_have_only_when_it_has_it() {
        // Given
        let plain = GlossaryTerm::unplaced("foo");
        let full = GlossaryTerm {
            index_key: Some("F".to_string()),
            sorted_as_shown: true,
            ..plain.clone()
        };
        for (term, written) in [(plain, false), (full, true)] {
            // When
            let json = serde_json::to_string(&term).unwrap();
            let loaded: GlossaryTerm = serde_json::from_str(&json).unwrap();

            // Then
            assert_eq!(json.contains("index_key"), written, "{json}");
            assert_eq!(json.contains("sorted_as_shown"), written, "{json}");
            assert_eq!(loaded, term);
        }
    }
}
