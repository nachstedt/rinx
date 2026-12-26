use serde::{Deserialize, Serialize};

/// Where a labeled `.. math::` lives, and which number it was given.
///
/// Unlike a label in [`crate::ProjectIndex::targets`], which maps to its
/// document alone, this carries a payload beyond the location: an `:eq:`
/// reference renders the equation's *number* as its link text, so the number
/// has to be resolved centrally — the referencing document cannot count the
/// equations of the document it points into.
///
/// Numbers are assigned per document, starting at 1, and only to equations
/// that carry a label. That is Sphinx's default behaviour (`math_number_all`
/// off, `math_numfig` off); the section-scoped `(1.2)` form is not supported.
///
/// The anchor is recorded, not derived from the label, since it depends on the
/// other equations of the page (`rinx_ast::DocumentAnchors`): `a_b` and `a b`
/// both ask for `equation-a-b`, so the later one gets a number instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationLocation {
    pub doc_path: String,
    pub number: usize,
    /// The `id` of the equation on its document's page.
    pub anchor: String,
    /// Whether its label is its `:name:` too, so that the target of `:ref:` by that
    /// name is this equation and no second thing.
    pub is_labelled_by_name: bool,
}

impl EquationLocation {
    #[must_use]
    pub fn new(doc_path: impl Into<String>, number: usize, anchor: impl Into<String>) -> Self {
        Self {
            doc_path: doc_path.into(),
            number,
            anchor: anchor.into(),
            is_labelled_by_name: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_records_the_document_the_number_and_the_anchor() {
        // Given / When
        let location = EquationLocation::new("guide/math.rst", 3, "equation-euler");

        // Then
        assert_eq!(location.doc_path, "guide/math.rst");
        assert_eq!(location.number, 3);
        assert_eq!(location.anchor, "equation-euler");
    }

    #[test]
    fn test_serialization_roundtrip() {
        // Given
        let location = EquationLocation::new("math.rst", 1, "equation-euler");

        // When
        let json = serde_json::to_string(&location).expect("Failed to serialize");
        let deserialized: EquationLocation =
            serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(location, deserialized);
    }
}
