//! The values a literal can spell, each with where it was written.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use crate::position::Span;

/// A literal value and the source range it was read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    pub kind: ValueKind,
    pub span: Span,
}

/// What a literal is: the subset of Python's `ast.literal_eval` a
/// configuration file is written in.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueKind {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    None,
    List(Vec<Value>),
    Tuple(Vec<Value>),
    /// The entries in the order written, a repeated key keeping its last
    /// value at its first key's place, as a Python `dict` does.
    Dict(Vec<(Value, Value)>),
    /// The elements in the order written, each once.
    Set(Vec<Value>),
}

impl Value {
    /// The string this value is, if it is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            ValueKind::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The elements of a list or a tuple — the two sequences a setting
    /// documented as a list is written as.
    #[must_use]
    pub fn as_sequence(&self) -> Option<&[Self]> {
        match &self.kind {
            ValueKind::List(items) | ValueKind::Tuple(items) => Some(items),
            _ => None,
        }
    }

    /// Whether `self` and `other` are the same Python value, wherever each
    /// was written. `True` and `1` are, since Python's dictionaries and sets
    /// treat them as one key; `1` and `1.0` are not told apart from two
    /// different keys, which no configuration this reads relies on.
    #[must_use]
    pub fn same_value(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }

    /// What makes [`Self::same_value`] tell it from another one, for finding it
    /// among many.
    pub(crate) fn identity(&self) -> Identity {
        let all = |items: &[Self]| items.iter().map(Self::identity).collect();
        match &self.kind {
            ValueKind::Str(text) => Identity::Text(text.clone()),
            ValueKind::Int(number) => Identity::Number(*number),
            ValueKind::Bool(flag) => Identity::Number(i64::from(*flag)),
            ValueKind::Float(number) => Identity::Fraction(number.to_bits()),
            ValueKind::None => Identity::None,
            ValueKind::List(items) => Identity::List(all(items)),
            ValueKind::Tuple(items) => Identity::Tuple(all(items)),
            ValueKind::Dict(entries) => Identity::Dict(
                entries
                    .iter()
                    .map(|(key, value)| (key.identity(), value.identity()))
                    .collect(),
            ),
            ValueKind::Set(items) => Identity::Set(items.iter().map(Self::identity).collect()),
        }
    }
}

/// A value without where it was written, equal for the same Python value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Identity {
    None,
    /// A whole number, or a boolean as the number it is.
    Number(i64),
    /// The bits of a float.
    Fraction(u64),
    Text(String),
    List(Vec<Self>),
    Tuple(Vec<Self>),
    Dict(Vec<(Self, Self)>),
    Set(BTreeSet<Self>),
}

/// The entries of a dict: a repeated key keeps its first place and gets the
/// last value, as in Python.
#[derive(Debug)]
pub(crate) struct Entries<T> {
    entries: Vec<(Value, T)>,
    /// Where each key stands in `entries`.
    places: BTreeMap<Identity, usize>,
}

impl<T> Entries<T> {
    pub(crate) const fn new() -> Self {
        Self {
            entries: Vec::new(),
            places: BTreeMap::new(),
        }
    }

    pub(crate) fn insert(&mut self, key: Value, value: T) {
        match self.places.entry(key.identity()) {
            Entry::Occupied(place) => self.entries[*place.get()].1 = value,
            Entry::Vacant(place) => {
                place.insert(self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    pub(crate) fn into_vec(self) -> Vec<(Value, T)> {
        self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::Position;

    fn value(kind: ValueKind, column: usize) -> Value {
        Value {
            kind,
            span: Span {
                start: Position { line: 1, column },
                end: Position {
                    line: 1,
                    column: column + 1,
                },
            },
        }
    }

    #[test]
    fn test_as_str_reads_only_a_string() {
        // When / Then
        assert_eq!(value(ValueKind::Str("a".into()), 1).as_str(), Some("a"));
        assert_eq!(value(ValueKind::Int(1), 1).as_str(), None);
    }

    #[test]
    fn test_as_sequence_reads_a_list_or_a_tuple() {
        // Given
        let items = vec![value(ValueKind::Int(1), 2)];

        // When / Then
        assert_eq!(
            value(ValueKind::List(items.clone()), 1).as_sequence(),
            Some(items.as_slice())
        );
        assert_eq!(
            value(ValueKind::Tuple(items.clone()), 1).as_sequence(),
            Some(items.as_slice())
        );
        assert_eq!(value(ValueKind::Set(items), 1).as_sequence(), None);
    }

    #[test]
    fn test_same_value_ignores_where_a_value_was_written() {
        // When / Then
        assert!(
            value(ValueKind::Str("a".into()), 1).same_value(&value(ValueKind::Str("a".into()), 9))
        );
        assert!(
            !value(ValueKind::Str("a".into()), 1).same_value(&value(ValueKind::Str("b".into()), 1))
        );
    }

    #[test]
    fn test_same_value_treats_equal_numbers_as_one_key() {
        // When / Then
        assert!(value(ValueKind::Float(0.5), 1).same_value(&value(ValueKind::Float(0.5), 1)));
        assert!(value(ValueKind::Bool(true), 1).same_value(&value(ValueKind::Int(1), 1)));
        assert!(!value(ValueKind::Int(1), 1).same_value(&value(ValueKind::Str("1".into()), 1)));
        assert!(value(ValueKind::None, 1).same_value(&value(ValueKind::None, 2)));
    }

    #[test]
    fn test_same_value_compares_containers_element_by_element() {
        // Given
        let one = || value(ValueKind::Int(1), 1);
        let two = || value(ValueKind::Int(2), 1);

        // When / Then
        assert!(
            value(ValueKind::Tuple(vec![one(), two()]), 1)
                .same_value(&value(ValueKind::Tuple(vec![one(), two()]), 5))
        );
        assert!(
            !value(ValueKind::List(vec![one()]), 1)
                .same_value(&value(ValueKind::Tuple(vec![one()]), 1))
        );
        assert!(
            value(ValueKind::Set(vec![one(), two()]), 1)
                .same_value(&value(ValueKind::Set(vec![two(), one()]), 1))
        );
        assert!(
            value(ValueKind::Dict(vec![(one(), two())]), 1)
                .same_value(&value(ValueKind::Dict(vec![(one(), two())]), 1))
        );
        assert!(
            !value(ValueKind::Dict(vec![(one(), two())]), 1)
                .same_value(&value(ValueKind::Dict(vec![(two(), one())]), 1))
        );
    }

    #[test]
    fn test_entries_keep_the_first_place_and_the_last_value_of_a_key() {
        // Given
        let text = |text: &str, line| value(ValueKind::Str(text.into()), line);
        let mut entries = Entries::new();

        // When
        entries.insert(text("a", 1), 1);
        entries.insert(text("b", 2), 2);
        entries.insert(text("a", 3), 3);

        // Then
        assert_eq!(entries.into_vec(), [(text("a", 1), 3), (text("b", 2), 2)]);
    }

    #[test]
    fn test_identity_tells_the_kinds_apart() {
        // Given
        let one = || value(ValueKind::Int(1), 1);
        let all = [
            value(ValueKind::None, 1),
            one(),
            value(ValueKind::Float(1.0), 1),
            value(ValueKind::Str("1".into()), 1),
            value(ValueKind::List(vec![one()]), 1),
            value(ValueKind::Tuple(vec![one()]), 1),
            value(ValueKind::Dict(vec![(one(), one())]), 1),
            value(ValueKind::Set(vec![one()]), 1),
        ];

        // When
        let identities: BTreeSet<Identity> = all.iter().map(Value::identity).collect();

        // Then
        assert_eq!(identities.len(), all.len());
    }
}
