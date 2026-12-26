//! Link definitions, `[label]: destination "title"`, and the table links are
//! looked up in.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::ops::Range;
use std::rc::Rc;

use crate::characters::is_label_space;
use crate::text::ZeroBasedSpan;

/// A label in the form in which two labels are compared: spaces collapsed and
/// trimmed, letters without their case (markdown-it's `normalizeReference`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkLabel(String);

impl LinkLabel {
    /// The label written as `text`, or `None` when that is blank.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let words: Vec<&str> = text
            .split(is_label_space)
            .filter(|word| !word.is_empty())
            .collect();
        // Lower case first: neither direction alone folds every letter.
        (!words.is_empty()).then(|| Self(words.join(" ").to_lowercase().to_uppercase()))
    }

    /// The normalized label.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A link definition as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkDefinition {
    /// The lines it covers.
    pub lines: Range<usize>,
    /// What links refer to it by.
    pub label: LinkLabel,
    /// The label between its brackets.
    pub label_span: ZeroBasedSpan,
    /// Where it leads, unescaped, but not percent-encoded.
    pub destination: String,
    /// The destination as written, its angle brackets included.
    pub destination_span: ZeroBasedSpan,
    /// The title, unless it is empty.
    pub title: Option<LinkTitle>,
}

/// The title of a [`LinkDefinition`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkTitle {
    /// Its text, unescaped.
    pub text: String,
    /// The title as written, its quotes included.
    pub span: ZeroBasedSpan,
}

/// The definitions of a document, by label.
///
/// Links share them rather than borrow them, so that more can be entered while
/// what was read from a text is still in use. A document is parsed on one
/// thread, so an [`Rc`] is enough.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkDefinitions {
    by_label: BTreeMap<LinkLabel, Rc<LinkDefinition>>,
}

impl LinkDefinitions {
    /// Enters `definition`, unless its label is defined already: the first
    /// definition of a label counts. Gives back one that does not, so that it
    /// can be reported.
    pub fn enter(&mut self, definition: LinkDefinition) -> Option<LinkDefinition> {
        match self.by_label.entry(definition.label.clone()) {
            Entry::Vacant(free) => {
                free.insert(Rc::new(definition));
                None
            }
            Entry::Occupied(_) => Some(definition),
        }
    }

    /// The definition that counts for `label`.
    #[must_use]
    pub fn get(&self, label: &LinkLabel) -> Option<&Rc<LinkDefinition>> {
        self.by_label.get(label)
    }

    /// Whether there is no definition.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_label.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::ZeroBasedPosition;

    fn definition(label: &str, destination: &str) -> LinkDefinition {
        let nowhere = ZeroBasedPosition { line: 0, column: 0 };
        let span = ZeroBasedSpan {
            start: nowhere,
            end: nowhere,
        };
        LinkDefinition {
            lines: 0..1,
            label: LinkLabel::new(label).expect("a label"),
            label_span: span,
            destination: destination.to_string(),
            destination_span: span,
            title: None,
        }
    }

    #[test]
    fn test_new_label_ignores_case_and_spacing() {
        // Given
        let written = ["Foo  bar", " foo\n\tBAR ", "FOO\u{a0}bar"];

        // When
        let labels = written.map(|text| LinkLabel::new(text).expect("a label"));

        // Then
        assert!(labels.iter().all(|label| label.as_str() == "FOO BAR"));
        assert_eq!(LinkLabel::new("ẞ"), LinkLabel::new("SS"));
        assert_eq!(LinkLabel::new("ϴ"), LinkLabel::new("θ"));
    }

    #[test]
    fn test_new_label_refuses_blank_text() {
        // Given / When / Then
        assert_eq!(LinkLabel::new(""), None);
        assert_eq!(LinkLabel::new(" \n\u{3000}"), None);
    }

    #[test]
    fn test_enter_keeps_the_first_definition_of_a_label() {
        // Given
        let mut definitions = LinkDefinitions::default();

        // When
        let first = definitions.enter(definition("a", "/1"));
        let second = definitions.enter(definition("A", "/2"));

        // Then
        assert_eq!(first, None);
        assert_eq!(second, Some(definition("a", "/2")));
        let label = LinkLabel::new("a").expect("a label");
        let found = definitions.get(&label).expect("a definition");
        assert_eq!(found.destination, "/1");
        assert!(!definitions.is_empty());
    }

    #[test]
    fn test_get_finds_nothing_for_an_unknown_label() {
        // Given
        let definitions = LinkDefinitions::default();

        // When / Then
        let label = LinkLabel::new("a").expect("a label");
        assert_eq!(definitions.get(&label), None);
        assert!(definitions.is_empty());
    }
}
