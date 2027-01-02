//! The namespace that the names of a document belong to.

use serde::{Deserialize, Serialize};

use crate::InventoryName;

/// What tells the labels, terms, domain objects and equations of one part of a
/// site from those of another (`docs/decisions/057-external-modules.md`).
///
/// Opaque: it has no name, or one that may also be an inventory's, as a
/// reference names both in the same way. It is written as its name, and as an
/// empty text where it has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Namespace(Option<InventoryName>);

/// Why a string is no name of a [`Namespace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidNamespace(String);

impl std::fmt::Display for InvalidNamespace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "'{}' is not a valid namespace: a reference has it in front of a name, as in \
             'extdocs:installation', so it may contain no whitespace, ':', '+', '`', '<' or '>'",
            self.0
        )
    }
}

impl std::error::Error for InvalidNamespace {}

impl Namespace {
    /// The namespace without a name, in which a project is that sets none.
    pub const UNNAMED: Self = Self(None);

    /// Its name, which is the prefix of its names elsewhere, if it has one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.0.as_ref().map(InventoryName::as_str)
    }

    /// Whether this is [`Self::UNNAMED`].
    #[must_use]
    pub const fn is_unnamed(&self) -> bool {
        self.0.is_none()
    }
}

impl TryFrom<String> for Namespace {
    type Error = InvalidNamespace;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if raw.is_empty() {
            return Ok(Self::UNNAMED);
        }
        match InventoryName::new(&raw) {
            Ok(name) => Ok(Self(Some(name))),
            Err(_) => Err(InvalidNamespace(raw)),
        }
    }
}

impl From<Namespace> for String {
    fn from(namespace: Namespace) -> Self {
        namespace.0.map_or_else(Self::new, Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_namespace_reads_back_what_it_is_written_as() {
        // Given
        for raw in ["", "extdocs"] {
            // When
            let namespace = Namespace::try_from(raw.to_string()).unwrap();

            // Then
            assert_eq!(namespace == Namespace::UNNAMED, raw.is_empty());
            let json = serde_json::to_string(&namespace).unwrap();
            assert_eq!(json, format!("\"{raw}\""));
            assert_eq!(serde_json::from_str::<Namespace>(&json).unwrap(), namespace);
        }
    }

    #[test]
    fn test_deserialize_refuses_what_is_no_name_of_an_inventory() {
        // Given / When / Then
        assert!(serde_json::from_str::<Namespace>("\"ext:docs\"").is_err());
    }
}
