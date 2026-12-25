//! The title of a link or an image, shown when the pointer rests on it.

use std::fmt;

use serde::{Deserialize, Serialize};

/// What an element's `title` attribute says, never empty.
///
/// `[text](uri "")` has no title rather than an empty one, as in MyST-Parser:
/// `None` is then the only way to say so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct AdvisoryTitle(String);

impl AdvisoryTitle {
    /// The title written as `text`, or `None` when nothing is.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        (!text.is_empty()).then_some(Self(text))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why an [`AdvisoryTitle`] could not be read: it is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyAdvisoryTitle;

impl fmt::Display for EmptyAdvisoryTitle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the title of a link or an image cannot be empty")
    }
}

impl TryFrom<String> for AdvisoryTitle {
    type Error = EmptyAdvisoryTitle;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text).ok_or(EmptyAdvisoryTitle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_has_no_title_for_an_empty_text() {
        // Given / When / Then
        assert_eq!(AdvisoryTitle::new(""), None);
        for text in ["A \"b\"", " "] {
            let title = AdvisoryTitle::new(text).expect("a title");
            assert_eq!(title.as_str(), text);
        }
    }

    #[test]
    fn test_a_title_is_a_string_in_the_ast_and_refused_when_empty() {
        // Given
        let title = AdvisoryTitle::new("a").expect("a title");

        // When
        let json = serde_json::to_string(&title).expect("it serializes");
        let read: AdvisoryTitle = serde_json::from_str(&json).expect("it deserializes");
        let empty = serde_json::from_str::<AdvisoryTitle>("\"\"");

        // Then
        assert_eq!(json, "\"a\"");
        assert_eq!(read, title);
        let error = empty.expect_err("an empty title").to_string();
        assert!(error.contains(&EmptyAdvisoryTitle.to_string()), "{error}");
    }
}
