//! The names a schema declares for a document to write: a role's, and those of
//! entity types and their sections, which are directives.
//!
//! A name neither reStructuredText nor Markdown can write is refused when the
//! schema loads; it would otherwise show as plain text in every document using
//! it. One that a single format can write is fine: `a__b` is a role in Markdown
//! only, `größe` in reStructuredText only.
//!
//! Attributes and relations have no such type: as options they may be called
//! anything, since a quoted key in Markdown (`"a: b": value`) holds any text.

use std::fmt;

use rinx_ast::{SourceFormat, is_role_name};
use serde::{Deserialize, Deserializer, Serialize};

use crate::role::BUILTIN_ROLE;

/// The name of a role, which a document of some format can write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoleName(String);

impl RoleName {
    /// `name` as a role's, or `None` when no document can write it.
    #[must_use]
    pub fn new(name: &str) -> Option<Self> {
        SourceFormat::ALL
            .into_iter()
            .any(|format| is_role_name(name, format))
            .then(|| Self(name.to_string()))
    }

    /// The name of the role every schema has.
    #[must_use]
    pub fn builtin() -> Self {
        Self(BUILTIN_ROLE.to_string())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RoleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RoleName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::new(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("no document can write role {name:?}")))
    }
}

/// The name of an entity type or a section, which a document of some format can
/// write as a directive's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DirectiveName(String);

impl DirectiveName {
    /// `name` as a directive's, or `None` when no document can write it.
    #[must_use]
    pub fn new(name: &str) -> Option<Self> {
        is_directive_name(name).then(|| Self(name.to_string()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DirectiveName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for DirectiveName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::new(&name).ok_or_else(|| {
            serde::de::Error::custom(format!("no document can write directive {name:?}"))
        })
    }
}

/// Whether a document can write `name` as a directive's.
///
/// Markdown takes any one word between its braces. reStructuredText reads a
/// name up to the first `::`, and one that is declared may hold spaces, more
/// leniently than docutils; behind `|` it reads a substitution definition.
fn is_directive_name(name: &str) -> bool {
    let is_word = !name.contains(char::is_whitespace);
    let ends_at_its_colons = format!("{name}::").find("::") == Some(name.len());
    !name.is_empty()
        && name.trim() == name
        && !name.contains(char::is_control)
        && (is_word || ends_at_its_colons && !name.starts_with('|'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_role_name_takes_what_either_format_can_write() {
        // Given — names of both, of reStructuredText alone, of Markdown alone
        for name in ["req", "my:req", "a.b", "größe", "a__b", "-x"] {
            // When
            let role = RoleName::new(name);

            // Then
            assert_eq!(role.as_ref().map(RoleName::as_str), Some(name));
            assert_eq!(role.map(|role| role.to_string()).as_deref(), Some(name));
        }
    }

    #[test]
    fn test_role_name_refuses_what_no_format_can_write() {
        // Given / When / Then
        for name in ["", " ", "a b", " a", "a`b", "a..b", "größe_", "a\nb"] {
            assert_eq!(RoleName::new(name), None, "{name:?}");
        }
    }

    #[test]
    fn test_the_builtin_role_name_is_one_a_document_can_write() {
        // Given / When / Then
        assert_eq!(RoleName::new(BUILTIN_ROLE), Some(RoleName::builtin()));
    }

    #[test]
    fn test_directive_name_takes_what_either_format_can_write() {
        // Given — a simple name, one with a space, and words of Markdown alone
        for name in ["req", "tool-req", "how to", "a::b", "a__b", "a:"] {
            // When
            let directive = DirectiveName::new(name);

            // Then
            assert_eq!(directive.as_ref().map(DirectiveName::as_str), Some(name));
            assert_eq!(directive.map(|d| d.to_string()).as_deref(), Some(name));
        }
    }

    #[test]
    fn test_directive_name_refuses_what_no_format_can_write() {
        // Given / When / Then
        for name in [
            "", " ", " a", "a ", "a\nb", "a\tb", "a b::c", "a b:", "|a| b", "|a b",
        ] {
            assert_eq!(DirectiveName::new(name), None, "{name:?}");
        }
    }

    #[test]
    fn test_names_are_checked_when_they_are_deserialized() {
        // Given
        let (good, bad) = ("\"req\"", "\"a b::c\"");

        // When
        let role: RoleName = serde_json::from_str(good).unwrap();
        let directive: DirectiveName = serde_json::from_str(good).unwrap();

        // Then
        assert_eq!(serde_json::to_string(&role).unwrap(), good);
        assert_eq!(serde_json::to_string(&directive).unwrap(), good);
        assert!(serde_json::from_str::<RoleName>(bad).is_err());
        assert!(serde_json::from_str::<DirectiveName>(bad).is_err());
    }
}
