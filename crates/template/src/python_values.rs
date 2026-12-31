//! The values of Python that `MiniJinja` has no type for: a set, and a dict of
//! which only a part is known.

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

/// `value`, which notes in `is_guessed` when something is asked for in it that is
/// not known.
pub(crate) fn noting_guesses(value: &Value, is_guessed: &Arc<AtomicBool>) -> Value {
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
}
