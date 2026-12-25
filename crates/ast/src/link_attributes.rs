//! What Markdown's attributes say of a link to an address:
//! `[text](address){.class target=_blank}`.

use serde::{Deserialize, Serialize};

/// The attributes of the `<a>` that a link to an address becomes, apart from
/// the address and the title. All are text as written, which the page escapes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAttributes {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// Where a browser opens the address: `_blank` is a tab of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// What the address is to the page, such as `noopener`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rel: Option<String>,
}

impl LinkAttributes {
    /// These attributes for a link to keep: `None` when they say nothing.
    #[must_use]
    pub fn boxed(self) -> Option<Box<Self>> {
        (self != Self::default()).then(|| Box::new(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_boxed_is_none_for_attributes_that_say_nothing() {
        // Given
        let opened = LinkAttributes {
            target: Some("_blank".to_string()),
            ..LinkAttributes::default()
        };

        // When
        let kept = [LinkAttributes::default(), opened.clone()].map(LinkAttributes::boxed);

        // Then
        assert_eq!(kept, [None, Some(Box::new(opened))]);
    }

    #[test]
    fn test_what_is_not_given_is_not_written() {
        // Given
        let attributes = LinkAttributes {
            classes: vec!["a".to_string()],
            ..LinkAttributes::default()
        };

        // When
        let json = serde_json::to_string(&attributes).expect("serializable");

        // Then
        assert_eq!(json, r#"{"classes":["a"]}"#);
    }
}
