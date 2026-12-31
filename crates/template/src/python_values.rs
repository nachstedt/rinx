//! The values of Python that `MiniJinja` has no type for: a set, and a dict, list,
//! tuple or set of which only a part is known.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use minijinja::Value;
use minijinja::value::{DynObject, Enumerator, Object, ObjectRepr};

/// A set, whose items are each there once, in the order written: that of Python
/// is another one in every run.
#[derive(Debug)]
pub(crate) struct Set(pub(crate) Vec<Value>);

impl Object for Set {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Iterable
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Values(self.0.clone())
    }
}

/// A dict of which some values, or some keys, could not be read.
///
/// It notes that an expression asked for what is not known. Whatever the
/// expression gives then is a guess.
#[derive(Debug)]
pub(crate) struct PartialMapping {
    /// The mapping of what is known. The value of a key whose own is not known
    /// is undefined, which none else is.
    entries: Value,
    /// Whether it may have keys besides these.
    may_have_more: bool,
    /// Whether anything was asked for that is not known.
    is_guessed: Arc<AtomicBool>,
}

impl PartialMapping {
    /// The dict of `pairs`, each with its value if that is known.
    pub(crate) fn new(
        pairs: impl IntoIterator<Item = (Value, Option<Value>)>,
        may_have_more: bool,
    ) -> Self {
        let pairs = pairs.into_iter();
        let pairs = pairs.map(|(key, value)| (key, value.unwrap_or(Value::UNDEFINED)));
        Self {
            entries: Value::from_pairs(pairs),
            may_have_more,
            is_guessed: Arc::default(),
        }
    }

    /// Whether it may have keys besides those it lists.
    pub(crate) const fn may_have_more(&self) -> bool {
        self.may_have_more
    }

    /// Each key, with its value if that is known. Nothing is noted.
    pub(crate) fn pairs(&self) -> impl Iterator<Item = (Value, Option<Value>)> {
        let pairs = self.entries.as_object().and_then(DynObject::try_iter_pairs);
        let pairs = pairs.into_iter().flatten();
        pairs.map(|(key, value)| (key, Some(value).filter(|it| !it.is_undefined())))
    }

    fn note_guess(&self) {
        self.is_guessed.store(true, Ordering::Relaxed);
    }
}

/// Which of Python's sequences one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceKind {
    List,
    Tuple,
    Set,
}

/// One part of a [`PartialSequence`].
#[derive(Debug, Clone)]
pub(crate) enum PartialItem {
    /// An item with its value.
    Known(Value),
    /// One item whose value is not known.
    Unknown,
    /// Any number of items that are not known.
    More,
}

/// A list, tuple or set of which some items could not be read. It notes what is
/// asked for that is not known, as a [`PartialMapping`] does.
#[derive(Debug)]
pub(crate) struct PartialSequence {
    kind: SequenceKind,
    items: Vec<PartialItem>,
    /// Whether anything was asked for that is not known.
    is_guessed: Arc<AtomicBool>,
}

impl PartialSequence {
    pub(crate) fn new(kind: SequenceKind, items: Vec<PartialItem>) -> Self {
        Self {
            kind,
            items,
            is_guessed: Arc::default(),
        }
    }

    pub(crate) const fn kind(&self) -> SequenceKind {
        self.kind
    }

    /// Its parts in order. Nothing is noted.
    pub(crate) fn items(&self) -> &[PartialItem] {
        &self.items
    }

    /// Notes that an expression depends on what is not known.
    pub(crate) fn note_guess(&self) {
        self.is_guessed.store(true, Ordering::Relaxed);
    }
}

impl Object for PartialSequence {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        match self.kind {
            SequenceKind::List | SequenceKind::Tuple => ObjectRepr::Seq,
            SequenceKind::Set => ObjectRepr::Iterable,
        }
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let index = key.as_usize()?;
        if self.kind == SequenceKind::Set {
            return None;
        }
        // Behind an unknown number of items, the place of none is known.
        let is_more = |item: &PartialItem| matches!(item, PartialItem::More);
        let known = self.items.iter().position(is_more);
        let item = match known {
            Some(known) if index >= known => &PartialItem::More,
            _ => self.items.get(index)?,
        };
        if let PartialItem::Known(value) = item {
            return Some(value.clone());
        }
        self.note_guess();
        Some(Value::UNDEFINED)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        let has_more = self
            .items
            .iter()
            .any(|item| matches!(item, PartialItem::More));
        // An item of a set may be there twice, so its length is not known either.
        // What `MiniJinja` makes of a part of a tuple would be shown as a list.
        if has_more || self.kind != SequenceKind::List {
            self.note_guess();
        }
        if self.kind == SequenceKind::Set {
            let known = self.items.iter().filter_map(|item| match item {
                PartialItem::Known(value) => Some(value.clone()),
                PartialItem::Unknown | PartialItem::More => None,
            });
            return Enumerator::Values(known.collect());
        }
        Enumerator::Seq(self.items.len())
    }
}

/// `value`, which notes in `is_guessed` when something is asked for in it that is
/// not known.
pub(crate) fn noting_guesses(value: &Value, is_guessed: &Arc<AtomicBool>) -> Value {
    if let Some(partial) = value.downcast_object_ref::<PartialSequence>() {
        let items = partial.items.iter().map(|item| match item {
            PartialItem::Known(value) => PartialItem::Known(noting_guesses(value, is_guessed)),
            PartialItem::Unknown | PartialItem::More => item.clone(),
        });
        return Value::from_object(PartialSequence {
            kind: partial.kind,
            items: items.collect(),
            is_guessed: Arc::clone(is_guessed),
        });
    }
    let Some(partial) = value.downcast_object_ref::<PartialMapping>() else {
        return value.clone();
    };
    let pairs = partial.pairs();
    let pairs = pairs.map(|(key, value)| (key, value.map(|it| noting_guesses(&it, is_guessed))));
    Value::from_object(PartialMapping {
        is_guessed: Arc::clone(is_guessed),
        ..PartialMapping::new(pairs, partial.may_have_more)
    })
}

impl Object for PartialMapping {
    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let value = self.entries.as_object()?.get_value(key);
        if value
            .as_ref()
            .map_or(self.may_have_more, Value::is_undefined)
        {
            self.note_guess();
        }
        value
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        if self.may_have_more {
            self.note_guess();
        }
        Enumerator::Values(self.pairs().map(|(key, _)| key).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_partial_mapping_notes_what_is_not_known() {
        // Given
        let is_guessed = Arc::new(AtomicBool::new(false));
        let inner = PartialMapping::new([("w".into(), None)], false);
        let pairs = [
            ("a".into(), Some(1.into())),
            ("v".into(), None),
            ("in".into(), Some(Value::from_object(inner))),
        ];
        let dict = Value::from_object(PartialMapping::new(pairs, false));
        let dict = noting_guesses(&dict, &is_guessed);
        let notes = |ask: &dyn Fn()| {
            ask();
            is_guessed.swap(false, Ordering::Relaxed)
        };
        let get = |dict: &Value, key: &str| dict.get_attr(key).unwrap_or_default();

        // When / Then
        assert!(!notes(&|| assert_eq!(get(&dict, "a"), Value::from(1))));
        assert!(!notes(&|| assert_eq!(dict.len(), Some(3))));
        assert!(!notes(&|| assert!(get(&dict, "none").is_undefined())));
        assert!(notes(&|| assert!(get(&dict, "v").is_undefined())));
        assert!(notes(&|| assert!(
            get(&get(&dict, "in"), "w").is_undefined()
        )));
    }

    #[test]
    fn test_a_partial_mapping_that_may_have_more_notes_each_question_about_its_keys() {
        // Given
        let dict = PartialMapping::new([("a".into(), Some(1.into()))], true);
        let dict = Arc::new(dict);
        let is_guess = || dict.is_guessed.swap(false, Ordering::Relaxed);

        // When / Then
        assert_eq!(dict.get_value(&"a".into()), Some(1.into()));
        assert!(!is_guess());
        assert_eq!(dict.get_value(&"b".into()), None);
        assert!(is_guess());
        assert_eq!(dict.enumerator_len(), Some(1));
        assert!(is_guess());
        assert!(dict.may_have_more());
        assert_eq!(dict.pairs().count(), 1);
        assert!(!is_guess());
    }

    #[test]
    fn test_a_partial_sequence_notes_what_is_not_known() {
        // Given
        let known = |value: i64| PartialItem::Known(value.into());
        let list = |items| Arc::new(PartialSequence::new(SequenceKind::List, items));
        let one = list(vec![known(1), PartialItem::Unknown, known(3)]);
        let more = list(vec![known(1), PartialItem::More, known(3)]);
        let set = Arc::new(PartialSequence::new(
            SequenceKind::Set,
            vec![known(1), PartialItem::Unknown],
        ));
        let get = |list: &Arc<PartialSequence>, index: usize| {
            let value = list.get_value(&index.into());
            (value, list.is_guessed.swap(false, Ordering::Relaxed))
        };
        let length = |list: &Arc<PartialSequence>| {
            let length = list.enumerator_len();
            (length, list.is_guessed.swap(false, Ordering::Relaxed))
        };

        // When / Then
        assert_eq!(get(&one, 0), (Some(1.into()), false));
        assert_eq!(get(&one, 1), (Some(Value::UNDEFINED), true));
        assert_eq!(get(&one, 2), (Some(3.into()), false));
        assert_eq!(get(&one, 3), (None, false));
        assert_eq!(length(&one), (Some(3), false));
        assert_eq!(get(&more, 0), (Some(1.into()), false));
        assert_eq!(get(&more, 2), (Some(Value::UNDEFINED), true));
        assert_eq!(get(&more, 9), (Some(Value::UNDEFINED), true));
        assert!(length(&more).1);
        assert_eq!(length(&set), (Some(1), true));
    }
}
