use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::target_name::TargetName;

/// What a glossary term is called: as its glossary spells it, but for runs of
/// whitespace, which are one space each.
///
/// Unlike a [`TargetName`] it keeps the case, which its `id`, the general
/// index and `objects.inv` show, and which tells `GIL` from `Gil`; unlike an
/// [`crate::ObjectName`] it is also found in another case, through
/// [`Self::spelled_like`]. Names that differ only in case are neighbours in
/// the order, which is what makes that a range of a map.
///
/// Its `Deserialize` refuses a name that is not in that form, as
/// [`TargetName`]'s does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TermName {
    /// The name without its case. First, since the derived order compares it
    /// first.
    folded: TargetName,
    written: String,
}

impl TermName {
    /// The name `raw` spells.
    #[must_use]
    pub fn new(raw: &str) -> Self {
        Self {
            folded: TargetName::new(raw),
            written: raw.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// The entries of `terms` whose name is this one but for case, this one's
    /// own included.
    pub fn spelled_like<'m, V>(
        &self,
        terms: &'m BTreeMap<Self, V>,
    ) -> impl Iterator<Item = (&'m Self, &'m V)> {
        let first = Self {
            folded: self.folded.clone(),
            written: String::new(),
        };
        terms
            .range(first..)
            .take_while(move |(name, _)| name.folded == self.folded)
    }
}

impl Serialize for TermName {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.written)
    }
}

impl<'de> Deserialize<'de> for TermName {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let name = Self::new(&raw);
        if name.written == raw {
            Ok(name)
        } else {
            Err(serde::de::Error::custom(format!(
                "term name {raw:?} is not in normalized form"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_keeps_the_case_and_collapses_whitespace() {
        // Given / When
        let name = TermName::new("  Big \t Term ");

        // Then
        assert_eq!(name.as_str(), "Big Term");
    }

    #[test]
    fn test_names_differing_in_case_are_different() {
        // Given / When / Then
        assert_ne!(TermName::new("GIL"), TermName::new("gil"));
    }

    #[test]
    fn test_spelled_like_finds_every_case_of_the_name_and_nothing_else() {
        // Given
        let terms: BTreeMap<TermName, char> = ["Gil", "GIL", "gi", "gilt", "Gim", "a", ""]
            .map(|name| (TermName::new(name), 'x'))
            .into();
        let spelled_like = |name: &str| -> Vec<&str> {
            TermName::new(name)
                .spelled_like(&terms)
                .map(|(found, _)| found.as_str())
                .collect()
        };

        // When / Then
        assert_eq!(spelled_like("gil"), ["GIL", "Gil"]);
        assert_eq!(spelled_like("GI"), ["gi"]);
        assert_eq!(spelled_like("b"), [""; 0]);
    }

    #[test]
    fn test_a_name_round_trips_as_its_spelling() {
        // Given
        let name = TermName::new("I/O-bound");

        // When
        let json = serde_json::to_string(&name).unwrap();

        // Then
        assert_eq!(json, "\"I/O-bound\"");
        assert_eq!(serde_json::from_str::<TermName>(&json).unwrap(), name);
    }

    #[test]
    fn test_deserialization_rejects_a_name_that_is_not_normalized() {
        // Given / When
        let error = serde_json::from_str::<TermName>("\"big  term\"").unwrap_err();

        // Then
        assert!(
            error
                .to_string()
                .contains("term name \"big  term\" is not in normalized form"),
            "{error}"
        );
    }
}
