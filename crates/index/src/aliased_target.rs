//! What an alias among a document's targets stands for.

use rinx_ast::{SectionId, TargetName};
use serde::{Deserialize, Serialize};

use crate::definition_sites::DefinitionKey;

/// What an indirect target — `.. _docs: install_`, or a label directly above
/// one — leads to in the end, in its own document. Never another alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AliasedTarget {
    /// An internal target, a `:name:` or an entity.
    Label(TargetName),
    /// A section, named by its title.
    Section(SectionId),
}

impl AliasedTarget {
    /// The definition this is, as the index names it.
    #[must_use]
    pub fn definition(&self) -> DefinitionKey {
        match self {
            Self::Label(name) => DefinitionKey::Label(name.clone()),
            Self::Section(id) => DefinitionKey::Section(id.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_definition_names_the_label_or_the_section() {
        // Given
        let name = TargetName::new("install");
        let id = SectionId::from_title("Install");

        // When / Then
        assert_eq!(
            AliasedTarget::Label(name.clone()).definition(),
            DefinitionKey::Label(name)
        );
        assert_eq!(
            AliasedTarget::Section(id.clone()).definition(),
            DefinitionKey::Section(id)
        );
    }
}
