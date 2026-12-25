use serde::{Deserialize, Serialize};

use crate::InventoryName;
use crate::domain::Domain;

/// What a [`Diagnostic`](crate::Diagnostic) is about, for a front end that
/// treats findings differently by their subject rather than by their code
/// alone.
///
/// The language server lowers an unknown directive that a declared Sphinx
/// extension provides, and a broken reference into a domain such an extension
/// fills (ADR-038 §5). Both facts were known where the diagnostic was raised
/// and lost in its message; carrying them here keeps the filter from parsing
/// prose. Only the findings such a filter asks about carry one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagnosticSubject {
    /// A directive, by the name docutils looks up: as written, in lower case,
    /// domain prefix included, as in `cpp:class`.
    Directive(String),
    /// An interpreted text role, named likewise.
    Role(String),
    /// An option a directive takes in the reference implementation and not in
    /// this build, both by their names as written.
    UnsupportedOption { directive: String, option: String },
    /// A reference into a domain's objects that resolved to nothing: a domain
    /// role, or `:option:` (the `std` domain's).
    DomainReference(Domain),
    /// An `:any:` reference that resolved to nothing, which could have named
    /// a target of any domain.
    AnyReference,
    /// An `:external+name:` reference naming an inventory this site does not
    /// hold — which the language server may simply not have loaded yet.
    Inventory(InventoryName),
    /// A toctree entry naming what its library's `deps` do not declare — what
    /// the language server needs to offer the dependency to add.
    UndeclaredToctreeEntry(UndeclaredEntry),
}

/// What an undeclared toctree entry was resolved to, against the document
/// writing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndeclaredEntry {
    /// A document, as its path from the source root, with or without its
    /// suffix — as the entry wrote it, since which format an undeclared
    /// document has is not known here. [`crate::find_named_document`] reads
    /// it.
    Document(String),
    /// A `:glob:` pattern, from the source root — the documents it would match are the project's to find.
    Glob(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serialization_roundtrips_every_subject() {
        // Given
        let subjects = [
            DiagnosticSubject::Directive("cpp:class".to_string()),
            DiagnosticSubject::Role("cpp:class".to_string()),
            DiagnosticSubject::UnsupportedOption {
                directive: "image".to_string(),
                option: "loading".to_string(),
            },
            DiagnosticSubject::DomainReference(Domain::C),
            DiagnosticSubject::AnyReference,
            DiagnosticSubject::Inventory(InventoryName::new("python").unwrap()),
            DiagnosticSubject::UndeclaredToctreeEntry(UndeclaredEntry::Document(
                "team_a/index.rst".to_string(),
            )),
            DiagnosticSubject::UndeclaredToctreeEntry(UndeclaredEntry::Glob(
                "team_b/*".to_string(),
            )),
        ];

        for subject in subjects {
            // When
            let json = serde_json::to_string(&subject).expect("Failed to serialize");
            let deserialized: DiagnosticSubject =
                serde_json::from_str(&json).expect("Failed to deserialize");

            // Then
            assert_eq!(deserialized, subject, "{json}");
        }
    }

    #[test]
    fn test_serialization_names_a_directive_subject_by_kind() {
        // Given
        let subject = DiagnosticSubject::Directive("automodule".to_string());

        // When
        let json = serde_json::to_string(&subject).expect("Failed to serialize");

        // Then
        assert_eq!(json, r#"{"directive":"automodule"}"#);
    }
}
