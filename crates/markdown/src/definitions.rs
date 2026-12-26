//! Link definitions, `[label]: destination "title"`, and the table links are
//! looked up in.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;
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
///
/// A clone is cheap and does not change when more is entered into the
/// original: both keep the same table, and each knows how much of it was
/// there.
#[derive(Clone, Default)]
pub struct LinkDefinitions {
    /// Each definition with the number of those entered before it.
    table: Rc<RefCell<DefinitionTable>>,
    /// How many definitions of the table are in this value: the first ones.
    count: usize,
    /// Those of the text around, whose labels are defined here as well.
    around: Option<Rc<LinkDefinitions>>,
}

type DefinitionTable = BTreeMap<LinkLabel, (usize, Rc<LinkDefinition>)>;

impl LinkDefinitions {
    /// The definitions of a text within one that has those in `around`: they
    /// count in it, and what is entered here is not in them.
    #[must_use]
    pub fn within(around: Self) -> Self {
        Self {
            around: Some(Rc::new(around)),
            ..Self::default()
        }
    }

    /// Enters `definition`, unless its label is defined already: the first
    /// definition of a label counts. Gives back one that does not, so that it
    /// can be reported.
    pub fn enter(&mut self, definition: LinkDefinition) -> Option<LinkDefinition> {
        let is_around = |around: &Rc<Self>| around.get(&definition.label).is_some();
        if self.around.as_ref().is_some_and(is_around) {
            return Some(definition);
        }
        self.leave_newer_ones();
        match self.table.borrow_mut().entry(definition.label.clone()) {
            Entry::Vacant(free) => {
                free.insert((self.count, Rc::new(definition)));
                self.count += 1;
                None
            }
            Entry::Occupied(_) => Some(definition),
        }
    }

    /// Takes a table of its own if a clone entered more into the shared one.
    fn leave_newer_ones(&mut self) {
        if self.table.borrow().len() == self.count {
            return;
        }
        let mut own = self.table.borrow().clone();
        own.retain(|_, (number, _)| *number < self.count);
        self.table = Rc::new(RefCell::new(own));
    }

    /// The definition that counts for `label`.
    #[must_use]
    pub fn get(&self, label: &LinkLabel) -> Option<Rc<LinkDefinition>> {
        let table = self.table.borrow();
        table
            .get(label)
            .filter(|(number, _)| *number < self.count)
            .map(|(_, definition)| Rc::clone(definition))
            .or_else(|| self.around.as_ref()?.get(label))
    }

    /// Whether there is no definition.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0 && self.around.as_ref().is_none_or(|around| around.is_empty())
    }
}

impl fmt::Debug for LinkDefinitions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let table = self.table.borrow();
        let own = table.values().filter(|(number, _)| *number < self.count);
        f.debug_list()
            .entries(own.map(|(_, definition)| definition))
            .entries(&self.around)
            .finish()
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
    fn test_a_clone_does_not_change_with_the_original() {
        // Given
        let mut original = LinkDefinitions::default();
        original.enter(definition("a", "/1"));
        let mut clone = original.clone();

        // When both go on
        let in_original = original.enter(definition("b", "/2"));
        let before = format!("{clone:?}");
        let in_clone = clone.enter(definition("B", "/3"));

        // Then
        assert_eq!((in_original, in_clone), (None, None));
        assert!(before.contains("/1") && !before.contains("/2"), "{before}");
        let label = LinkLabel::new("b").expect("a label");
        let destination =
            |from: &LinkDefinitions| from.get(&label).map(|found| found.destination.clone());
        assert_eq!(destination(&original).as_deref(), Some("/2"));
        assert_eq!(destination(&clone).as_deref(), Some("/3"));
        let first = LinkLabel::new("a").expect("a label");
        assert!(original.get(&first).is_some() && clone.get(&first).is_some());
    }

    #[test]
    fn test_within_knows_those_around_and_keeps_its_own() {
        // Given
        let mut around = LinkDefinitions::default();
        around.enter(definition("a", "/1"));
        let mut within = LinkDefinitions::within(around.clone());
        let is_empty = within.is_empty();

        // When
        let new = within.enter(definition("b", "/2"));
        let known = within.enter(definition("A", "/3"));

        // Then
        assert_eq!((new, known), (None, Some(definition("a", "/3"))));
        assert!(!is_empty);
        assert!(LinkDefinitions::within(LinkDefinitions::default()).is_empty());
        let destination = |from: &LinkDefinitions, label| {
            let label = LinkLabel::new(label).expect("a label");
            from.get(&label).map(|found| found.destination.clone())
        };
        assert_eq!(destination(&within, "a").as_deref(), Some("/1"));
        assert_eq!(destination(&within, "b").as_deref(), Some("/2"));
        assert_eq!(destination(&around, "b"), None);
        assert!(format!("{within:?}").contains("/1"));
    }

    #[test]
    fn test_leave_newer_ones_copies_only_after_a_clone_entered_more() {
        // Given
        let mut definitions = LinkDefinitions::default();
        definitions.enter(definition("a", "/1"));
        let mut other = definitions.clone();

        // When / Then
        definitions.leave_newer_ones();
        assert!(Rc::ptr_eq(&definitions.table, &other.table));
        other.enter(definition("b", "/2"));
        definitions.leave_newer_ones();
        assert!(!Rc::ptr_eq(&definitions.table, &other.table));
        assert_eq!(definitions.table.borrow().len(), 1);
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
