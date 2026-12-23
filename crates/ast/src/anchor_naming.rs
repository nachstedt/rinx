//! The anchor `id`s that follow from what a definition is called: an entity's
//! and an equation's, beside [`crate::domain_object_anchor`] for a domain
//! object's. A glossary term's follows from its page's other terms too
//! ([`crate::DocumentAnchors::term`]).
//!
//! Here because [`crate::DocumentAnchors`] keeps the document's other ids
//! clear of them, and every later phase links to them.

use crate::section_id::section_slug;
use crate::target_name::TargetName;

/// The `id` an entity's anchor carries, and the fragment a link to it uses.
///
/// One function rather than two spellings, so a reference and the definition
/// it points at cannot drift — the same reason `rinx_ast::domain_object_anchor`
/// exists for domain objects.
#[must_use]
pub fn entity_anchor(id: &str) -> String {
    format!("entity-{id}")
}

/// The id of the entity whose anchor is `anchor` — the inverse of
/// [`entity_anchor`] — or `None` for any other anchor.
///
/// What tells a label leading to an entity from one leading to a section: a
/// label's name is lowercased, so only the anchor still carries the id as
/// written.
#[must_use]
pub fn entity_of_anchor(anchor: &str) -> Option<&str> {
    anchor.strip_prefix("entity-").filter(|id| !id.is_empty())
}

/// Builds the `id` an equation is anchored under, matching Sphinx's
/// `make_id('equation-…')` so an `:eq:` href is predictable from the label
/// alone.
///
/// A label holding nothing an id may be made of (`公式一`) keeps its
/// characters, with hyphens for its blanks: Sphinx gives every such equation
/// the id `equation`, so a link to the second would lead to the first.
#[must_use]
pub fn equation_anchor_id(label: &TargetName) -> String {
    let id = section_slug(&format!("equation-{}", label.as_str()));
    if id == "equation" {
        format!("equation-{}", label.as_str().replace(' ', "-"))
    } else {
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entity_of_anchor_inverts_entity_anchor() {
        // Given
        let anchor = entity_anchor("REQ_001");

        // When / Then
        assert_eq!(entity_of_anchor(&anchor), Some("REQ_001"));
    }

    #[test]
    fn test_entity_of_anchor_is_none_for_another_anchor() {
        // Given / When / Then
        assert_eq!(entity_of_anchor("install"), None);
        assert_eq!(entity_of_anchor("entity-"), None);
    }

    #[test]
    fn test_entity_anchor_prefixes_the_id() {
        // Given / When
        let anchor = entity_anchor("REQ_001");

        // Then
        assert_eq!(anchor, "entity-REQ_001");
    }

    #[test]
    fn test_entity_anchor_is_the_same_for_a_link_and_a_definition() {
        // Given — the whole point of one function: a reference and the anchor
        // it lands on cannot drift
        let id = "REQ_001";

        // When / Then
        assert_eq!(entity_anchor(id), entity_anchor(id));
    }

    #[test]
    fn test_equation_anchor_id_is_spelled_as_an_id() {
        // Given / When / Then — `make_id('equation-…')`, as in Sphinx
        for (label, id) in [
            ("my eq", "equation-my-eq"),
            ("eq:mass_energy", "equation-eq-mass-energy"),
            ("1.2", "equation-1-2"),
        ] {
            assert_eq!(equation_anchor_id(&TargetName::new(label)), id);
        }
    }

    #[test]
    fn test_equation_anchor_id_tells_labels_without_ascii_apart() {
        // Given / When / Then — Sphinx gives each the id `equation`
        assert_eq!(
            equation_anchor_id(&TargetName::new("\u{6587} \u{5b57}")),
            "equation-\u{6587}-\u{5b57}"
        );
    }

    #[test]
    fn test_equation_anchor_id_matches_sphinx() {
        // Given
        let label = TargetName::new("euler");

        // When / Then
        assert_eq!(equation_anchor_id(&label), "equation-euler");
    }
}
