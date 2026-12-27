use rinx_ast::{SectionId, Toctree};
use serde::{Deserialize, Serialize};

/// One document's heading hierarchy, as a `.. toctree::` needs to see it.
///
/// Sphinx's toctree lists the sections *inside* each document it references,
/// down to `:maxdepth:` — which is exactly what `:titlesonly:` switches off.
/// Rendering either option faithfully needs to know a referenced document's
/// headings while rendering a *different* document, so the outline has to
/// travel through the project index.
///
/// This is per-document data, built by `analyze()` and merged like
/// `document_titles`, which is what lets the language server fold one
/// analysis per document into a current outline. That is the reason
/// sections are stored per document here and expanded at render time,
/// rather than being baked into a single
/// section-expanded navigation tree — such a tree would repeat every section
/// under every toctree that reaches it, and could not be merged per document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentOutline {
    /// The document's top-level sections, in document order.
    ///
    /// When a document's headings hang off a single level-1 heading, that
    /// heading is the *document title* rather than a section — it is already
    /// represented by the document's own entry in a toctree — so this holds
    /// its children instead of the heading itself.
    pub sections: Vec<OutlineSection>,
    /// The one of `sections` that is the document's title, where there are
    /// several level-1 headings and so the title is a section as well.
    ///
    /// Recorded rather than told from the texts: a section below the title may
    /// repeat it, and an id is not the slug of the text a reader sees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_section: Option<SectionId>,
    /// The sections in the content of domain objects other than modules, those of
    /// each content by themselves, in document order.
    ///
    /// They can be linked to and searched for, but no toctree or
    /// `.. contents::` around the object lists them, and they have no number: as
    /// in Sphinx, which looks for sections directly in sections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_sections: Vec<OutlineSection>,
}

/// One section within a document, and the sections nested under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineSection {
    /// The heading's plain text, with inline markup already flattened.
    pub title: String,
    /// The anchor the heading renders with, from the same
    /// `rinx_ast::DocumentAnchors` the renderer uses — so a
    /// link built from this can never miss the heading it points at.
    pub id: SectionId,
    pub children: Vec<Self>,
}

impl DocumentOutline {
    /// Whether the document has no sections at all, so that there is nothing to
    /// record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.object_sections.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(title: &str, children: Vec<OutlineSection>) -> OutlineSection {
        OutlineSection {
            title: title.to_string(),
            id: SectionId::from_title(title),
            children,
        }
    }

    #[test]
    fn test_default_outline_is_empty() {
        // Given / When
        let outline = DocumentOutline::default();

        // Then
        assert!(outline.is_empty());
    }

    #[test]
    fn test_outline_with_a_section_is_not_empty() {
        // Given
        let outline = DocumentOutline {
            title_section: None,
            object_sections: Vec::new(),
            sections: vec![section("Overview", vec![])],
        };

        // When / Then
        assert!(!outline.is_empty());
    }

    #[test]
    fn test_outline_round_trips_through_json() {
        // Given — a nested outline, since the recursion is what serializes.
        let outline = DocumentOutline {
            title_section: None,
            object_sections: Vec::new(),
            sections: vec![
                section("Overview", vec![section("Details", vec![])]),
                section("Reference", vec![]),
            ],
        };

        // When
        let json = serde_json::to_string(&outline).expect("serializes");
        let restored: DocumentOutline = serde_json::from_str(&json).expect("deserializes");

        // Then
        assert_eq!(restored, outline);
    }

    #[test]
    fn test_outline_writes_its_title_section_only_where_there_is_one() {
        // Given
        let plain = DocumentOutline::default();
        let titled = DocumentOutline {
            sections: vec![section("Overview", vec![])],
            title_section: Some(SectionId::from_title("Overview")),
            object_sections: Vec::new(),
        };

        // When
        let json = serde_json::to_string(&plain).expect("serializes");
        let restored: DocumentOutline =
            serde_json::from_str(&serde_json::to_string(&titled).expect("serializes"))
                .expect("deserializes");

        // Then — so an index written before the field existed still loads
        assert_eq!(json, r#"{"sections":[]}"#);
        assert_eq!(
            serde_json::from_str::<DocumentOutline>(&json).unwrap(),
            plain
        );
        assert_eq!(restored, titled);
    }

    #[test]
    fn test_outline_rejects_a_section_id_that_is_not_normalized() {
        // Given — `SectionId` re-validates on load, so a hand-edited index
        // fails loudly rather than emitting a link to a nonexistent anchor.
        let json = r#"{"sections":[{"title":"Overview","id":"Not A Slug","children":[]}]}"#;

        // When
        let restored: Result<DocumentOutline, _> = serde_json::from_str(json);

        // Then
        assert!(restored.is_err());
    }
}

/// One `.. toctree::` directive, with where in its document it was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentToctree {
    pub toctree: Toctree,
    pub place: ToctreePlace,
}

/// Where in its document's outline a toctree was written.
///
/// Sphinx lists a toctree's entries among the document's sections at the
/// position of the directive: under the section around it, behind those of its
/// subsections that stand above it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToctreePlace {
    pub parent: ToctreeParent,
    /// How many of the sections directly in `parent` start above the toctree.
    pub sections_before: usize,
}

/// What a toctree was written directly in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToctreeParent {
    /// The page, in none of its sections. A lone title counts as one of the
    /// sections in it.
    Page,
    /// The lone title of the page, which is no section of the
    /// [`DocumentOutline`].
    #[default]
    Title,
    Section(SectionId),
}

#[cfg(test)]
mod document_toctree_tests {
    use super::*;

    #[test]
    fn test_document_toctree_round_trips_through_json() {
        // Given
        let placed = DocumentToctree {
            toctree: Toctree::default(),
            place: ToctreePlace {
                parent: ToctreeParent::Section(SectionId::from_title("Advanced")),
                sections_before: 2,
            },
        };

        // When
        let json = serde_json::to_string(&placed).expect("serializes");
        let restored: DocumentToctree = serde_json::from_str(&json).expect("deserializes");

        // Then
        assert_eq!(restored, placed);
    }
}
