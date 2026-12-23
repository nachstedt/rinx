use serde::{Deserialize, Serialize};

/// Where a glossary term is defined.
///
/// The anchor is recorded, not derived from the name, since it depends on the
/// other terms of the page (`rinx_ast::DocumentAnchors`): `C` and `C++` both
/// ask for `term-C`, so the later one gets a number instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermLocation {
    pub doc_path: String,
    /// The `id` of the term on its document's page.
    pub anchor: String,
}

impl TermLocation {
    #[must_use]
    pub fn new(doc_path: impl Into<String>, anchor: impl Into<String>) -> Self {
        Self {
            doc_path: doc_path.into(),
            anchor: anchor.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_records_the_document_and_the_anchor() {
        // Given / When
        let location = TermLocation::new("glossary.rst", "term-GIL");

        // Then
        assert_eq!(location.doc_path, "glossary.rst");
        assert_eq!(location.anchor, "term-GIL");
    }
}
