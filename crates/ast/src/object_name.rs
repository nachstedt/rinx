use serde::{Deserialize, Serialize};

/// The qualified name of a domain object — a Python or C object or a
/// command-line option — exactly as its definition or reference spells it.
///
/// Unlike a [`crate::TargetName`], which folds case and whitespace because a
/// reST label and a glossary term are matched that way, an object name is
/// kept verbatim: Sphinx keys `py`, `c` and `std:cmdoption` objects
/// case-sensitively, so `PyObject_Malloc` and `PyObject_MALLOC`, or the
/// options `-X` and `-x`, are different objects. A type of its own, so a name
/// from one namespace cannot be looked up in the other by accident.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectName(String);

impl ObjectName {
    /// Wraps `name` as it is: no case folding, no whitespace collapsing.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self(name.to_string())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_object_name_keeps_the_spelling() {
        // Given
        let raw = "PyObject_Malloc";

        // When
        let name = ObjectName::new(raw);

        // Then
        assert_eq!(name.as_str(), "PyObject_Malloc");
    }

    #[test]
    fn test_object_names_differing_in_case_are_distinct() {
        // Given
        let macro_name = ObjectName::new("PyObject_MALLOC");
        let function_name = ObjectName::new("PyObject_Malloc");

        // When
        let equal = macro_name == function_name;

        // Then
        assert!(!equal);
    }

    #[test]
    fn test_object_name_serializes_as_a_plain_string() {
        // Given
        let name = ObjectName::new("pkg.Greeter");

        // When
        let json = serde_json::to_string(&name).unwrap();
        let back: ObjectName = serde_json::from_str(&json).unwrap();

        // Then
        assert_eq!(json, "\"pkg.Greeter\"");
        assert_eq!(back, name);
    }
}
