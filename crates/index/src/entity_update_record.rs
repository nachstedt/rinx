use rinx_scope::Scope;
use serde::{Deserialize, Serialize};

/// One `.. entity-update::`/`.. needextend::` directive as the merged index
/// knows it — per-document data, exactly like [`crate::DocumentToctree`],
/// since the directive's own text is a fact about the document that wrote it.
/// What it *does* is a project-wide operation, applied afterwards by
/// `rinx_analyzer::apply_entity_updates`; this only records intent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityUpdateRecord {
    /// The document that wrote this directive — where a `.. noqa:` for one of
    /// its diagnostics would go.
    pub doc_path: String,
    /// The directive, its body made readable away from its document: each
    /// reference to one of the document's own hyperlink targets carries the
    /// URI it leads to, relative to that document's page.
    pub update: rinx_ast::EntityUpdate,
    /// The scope the body is written in, which its domain-object, `:any:` and
    /// `:option:` references are resolved in.
    #[serde(default, skip_serializing_if = "is_empty_scope")]
    pub scope: Scope,
    /// How many of the document's captioned elements
    /// ([`rinx_ast::enumerable_elements`]) are written before the body — what
    /// finds the numbers of those in it among
    /// [`crate::ProjectIndex::element_numbers`].
    #[serde(default)]
    pub captions_before: usize,
}

/// Whether `scope` is the one every document starts in, which most updates
/// are written in and is left out of the index.
fn is_empty_scope(scope: &Scope) -> bool {
    *scope == Scope::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> EntityUpdateRecord {
        EntityUpdateRecord {
            doc_path: "specs/boot.rst".to_string(),
            update: rinx_ast::EntityUpdate::new(
                rinx_ast::EntityUpdateSource::EntityUpdate,
                rinx_ast::UpdateTarget {
                    candidate_id: rinx_ast::EntityId::new("REQ_001").ok().map(Into::into),
                    filter: None,
                    raw: "REQ_001".to_string(),
                },
            ),
            scope: Scope::default(),
            captions_before: 0,
        }
    }

    #[test]
    fn test_a_record_keeps_the_scope_it_was_written_in() {
        // Given
        let mut original = record();
        original.scope.python.set_module("pkg");
        original.scope.c.push_namespace("geometry");
        original.scope.program.set("tool");

        // When
        let json = serde_json::to_string(&original).unwrap();
        let restored: EntityUpdateRecord = serde_json::from_str(&json).unwrap();

        // Then
        assert_eq!(original, restored);
    }

    #[test]
    fn test_a_record_leaves_the_empty_scope_out() {
        // Given / When
        let json = serde_json::to_string(&record()).unwrap();

        // Then
        assert!(!json.contains("scope"), "{json}");
    }

    #[test]
    fn test_a_record_survives_a_serialization_round_trip() {
        // Given
        let original = record();

        // When
        let json = serde_json::to_string(&original).unwrap();
        let restored: EntityUpdateRecord = serde_json::from_str(&json).unwrap();

        // Then
        assert_eq!(original, restored);
    }
}
