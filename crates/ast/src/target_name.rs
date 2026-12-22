use serde::{Deserialize, Serialize};

/// A normalized reST target name.
///
/// reST target names are case-insensitive and all internal whitespace
/// is collapsed to a single space. This opaque type enforces that invariant.
///
/// Its `Deserialize` refuses a name that is not in that form, as
/// [`crate::SectionId`]'s does: a `.ast` or index file is a build artifact,
/// and since every lookup normalizes its key, a stale or hand-edited name
/// would otherwise load as one no reference can ever reach.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct TargetName(String);

impl TargetName {
    /// Creates a new `TargetName`, applying whitespace collapse and lowercasing.
    #[must_use]
    pub fn new(raw: &str) -> Self {
        let normalized = raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        Self(normalized)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for TargetName {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let name = Self::new(&raw);
        if name.0 == raw {
            Ok(name)
        } else {
            Err(serde::de::Error::custom(format!(
                "target name {raw:?} is not in normalized form"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    /// Text dense in what normalization touches: every kind of whitespace,
    /// and letters whose lowercase is longer, depends on their neighbours, or
    /// is shared with another letter — next to arbitrary characters.
    fn name_like_text() -> impl Strategy<Value = String> {
        let character = prop_oneof![
            proptest::sample::select(vec![
                ' ', '\t', '\n', '\r', '\u{85}', '\u{a0}', '\u{2003}', '\u{3000}', '\u{200b}',
                '\u{307}', '\'', 'A', 'b', 'Σ', 'σ', 'ς', 'İ', 'I', 'ı', 'ß', 'ẞ', 'ǅ', 'K', 'Å',
            ]),
            any::<char>(),
        ];
        proptest::collection::vec(character, 0..24).prop_map(String::from_iter)
    }

    proptest! {
        #[test]
        fn test_new_is_idempotent(raw in name_like_text()) {
            // Given
            let once = TargetName::new(&raw);

            // When
            let twice = TargetName::new(once.as_str());

            // Then
            prop_assert_eq!(twice, once);
        }

        #[test]
        fn test_every_constructed_name_survives_a_serialization_round_trip(
            raw in name_like_text()
        ) {
            // Given
            let name = TargetName::new(&raw);

            // When
            let json = serde_json::to_string(&name).unwrap();
            let restored: TargetName = serde_json::from_str(&json).unwrap();

            // Then
            prop_assert_eq!(restored, name);
        }
    }

    #[test]
    fn test_new_is_idempotent_for_every_character() {
        for character in '\0'..=char::MAX {
            // Given — the character alone and inside a word, since the
            // lowercase of a sigma depends on where it stands
            for raw in [character.to_string(), format!("a{character}b {character}")] {
                let once = TargetName::new(&raw);

                // When
                let twice = TargetName::new(once.as_str());

                // Then
                assert_eq!(twice, once, "for {character:?}");
            }
        }
    }

    #[test]
    fn test_deserialization_accepts_a_normalized_name() {
        // Given
        let json = "\"my label\"";

        // When
        let name: TargetName = serde_json::from_str(json).unwrap();

        // Then
        assert_eq!(name, TargetName::new("My  Label"));
    }

    #[test]
    fn test_deserialization_rejects_a_name_that_is_not_normalized() {
        // Given — a wrong case, and whitespace no constructed name holds
        for raw in [
            "My label",
            "my  label",
            " my label",
            "my label ",
            "my\tlabel",
        ] {
            let json = serde_json::to_string(raw).unwrap();

            // When
            let error = serde_json::from_str::<TargetName>(&json).unwrap_err();

            // Then
            assert!(
                error
                    .to_string()
                    .contains(&format!("target name {raw:?} is not in normalized form")),
                "for {raw:?}: {error}"
            );
        }
    }

    #[test]
    fn test_deserialization_checks_a_map_key() {
        // Given — how the project index holds most of its names
        let json = r#"{"My  Label": "guide.rst"}"#;

        // When
        let result = serde_json::from_str::<BTreeMap<TargetName, String>>(json);

        // Then
        assert!(result.is_err());
    }

    #[test]
    fn test_target_name_normalization() {
        // Given
        let raw = "  My   Target  Name  ";

        // When
        let target = TargetName::new(raw);

        // Then
        assert_eq!(target.as_str(), "my target name");
    }

    #[test]
    fn test_target_name_equality() {
        // Given
        let raw1 = "My Target";
        let raw2 = "my   target";
        let raw3 = "  MY TARGET  ";
        let raw4 = "Different Target";

        // When
        let target1 = TargetName::new(raw1);
        let target2 = TargetName::new(raw2);
        let target3 = TargetName::new(raw3);
        let target4 = TargetName::new(raw4);

        // Then
        assert_eq!(target1, target2);
        assert_eq!(target1, target3);
        assert_eq!(target2, target3);

        assert_ne!(target1, target4);
    }
}
