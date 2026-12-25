//! The slug of a Markdown heading, by which a link such as
//! `[](page.md#my-heading)` names it.
//!
//! The parser makes it from the title with the function the library sets, and
//! numbers those of one document. It is no [`SectionId`](crate::SectionId):
//! docutils makes that of the same title in another way.

use serde::{Deserialize, Serialize};

/// What a link names a heading by. No two headings of a document have the same,
/// and it is not empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawHeadingSlug")]
pub struct HeadingSlug {
    text: String,
    #[serde(skip_serializing_if = "is_default")]
    only_in_links: bool,
}

/// A [`HeadingSlug`] as a file holds it, which may be stale or edited.
#[derive(Deserialize)]
struct RawHeadingSlug {
    text: String,
    #[serde(default)]
    only_in_links: bool,
}

/// Whether `value` is the one a file leaves out.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl TryFrom<RawHeadingSlug> for HeadingSlug {
    type Error = &'static str;

    fn try_from(raw: RawHeadingSlug) -> Result<Self, Self::Error> {
        Self::new(raw.text, !raw.only_in_links).ok_or("a heading's slug is empty")
    }
}

impl HeadingSlug {
    /// The slug `text`, or `None` when that is empty. `in_page` is whether the
    /// page has an element with it as its id.
    #[must_use]
    pub fn new(text: impl Into<String>, in_page: bool) -> Option<Self> {
        let text = text.into();
        (!text.is_empty()).then_some(Self {
            text,
            only_in_links: !in_page,
        })
    }

    /// The slug itself.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the page is to have an element with this id, so that an address
    /// from elsewhere may end in it.
    #[must_use]
    pub const fn is_in_page(&self) -> bool {
        !self.only_in_links
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_slug_is_never_empty() {
        // Given / When / Then
        assert_eq!(HeadingSlug::new("", true), None);
        assert!(serde_json::from_str::<HeadingSlug>(r#"{"text":""}"#).is_err());
    }

    #[test]
    fn test_a_slug_is_read_as_it_is_written() {
        // Given
        for (in_page, written) in [
            (true, r#"{"text":"a"}"#),
            (false, r#"{"text":"a","only_in_links":true}"#),
        ] {
            let slug = HeadingSlug::new("a", in_page).expect("a slug");

            // When / Then
            assert_eq!(serde_json::to_string(&slug).expect("JSON"), written);
            let read: HeadingSlug = serde_json::from_str(written).expect("a slug");
            assert_eq!(read, slug);
            assert_eq!((read.as_str(), read.is_in_page()), ("a", in_page));
        }
    }
}
