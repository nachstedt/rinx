//! What a template's `filter()` may still take, counted while it is evaluated.
//!
//! The work of a filter depends on the entities: on the fields that `and` and
//! `or` get to, and on how long their lists and texts are. A price fixed before
//! would be far too high for `id == "REQ_1"`, or far too low for a long list.

use std::borrow::Cow;
use std::cell::Cell;

use rinx_filter::{FieldName, FieldValue, FilterSubject};

/// How many steps of a filter one unit of fuel pays for. Measured in a release
/// build, all the fuel of a template is spent on them within two seconds.
const STEPS_PER_FUEL: u64 = 4;

/// To find a field of an entity.
const FIELD_STEPS: u64 = 2;

/// To hand an id to the template.
const MATCH_STEPS: u64 = 4;

/// How many items of a list are compared in one step.
const ITEMS_PER_STEP: usize = 2;

/// How many bytes are searched or copied in one step.
const BYTES_PER_STEP: usize = 32;

/// How many bytes of a filter are parsed for one unit of fuel.
const PARSED_BYTES_PER_FUEL: usize = 2;

/// The fuel for parsing `expression`.
pub(crate) const fn parse_fuel(expression: &str) -> u64 {
    (expression.len() / PARSED_BYTES_PER_FUEL) as u64
}

/// The steps that are left to one call of `filter()`.
pub(crate) struct FilterBudget {
    given: u64,
    left: Cell<u64>,
    /// What each entity takes, whatever its fields: the constants in the filter.
    entity_steps: u64,
}

impl FilterBudget {
    /// The steps that `fuel` pays for, to evaluate `expression`.
    pub(crate) fn new(fuel: u64, expression: &str) -> Self {
        let given = fuel.saturating_mul(STEPS_PER_FUEL);
        Self {
            given,
            left: Cell::new(given),
            entity_steps: steps_for(expression),
        }
    }

    /// The fuel for the steps taken; all that was given once they ran out.
    pub(crate) fn fuel_used(&self) -> u64 {
        (self.given - self.left.get()).div_ceil(STEPS_PER_FUEL)
    }

    /// Takes the steps for one more entity, or answers that none are left.
    pub(crate) fn take_entity(&self) -> bool {
        self.take(self.entity_steps)
    }

    /// Takes the steps for handing `id` to the template.
    pub(crate) fn take_match(&self, id: &str) {
        self.take(MATCH_STEPS + steps_for(id));
    }

    /// `subject`, with every field that is read taken from this budget.
    pub(crate) fn metered<'a, S: FilterSubject>(&'a self, subject: &'a S) -> Metered<'a, S> {
        Metered {
            budget: self,
            subject,
        }
    }

    /// Takes `steps`, and answers whether any are left.
    fn take(&self, steps: u64) -> bool {
        self.left.set(self.left.get().saturating_sub(steps));
        self.left.get() > 0
    }
}

/// A subject whose fields are paid for. Once nothing is left it has no more
/// fields, which soon ends the evaluation, whose result is not used then.
pub(crate) struct Metered<'a, S> {
    budget: &'a FilterBudget,
    subject: &'a S,
}

impl<S: FilterSubject> FilterSubject for Metered<'_, S> {
    fn field(&self, name: &FieldName) -> Cow<'_, FieldValue> {
        let value = self.subject.field(name);
        let steps = match &*value {
            FieldValue::Text(text) => steps_for(text),
            FieldValue::List(items) => (items.len() / ITEMS_PER_STEP) as u64,
            FieldValue::Missing | FieldValue::Int(_) | FieldValue::Bool(_) => 0,
        };
        if self.budget.take(FIELD_STEPS + steps) {
            value
        } else {
            Cow::Owned(FieldValue::Missing)
        }
    }
}

/// The steps for going through `text`.
const fn steps_for(text: &str) -> u64 {
    (text.len() / BYTES_PER_STEP) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A subject whose every field is the same.
    struct Same(FieldValue);

    impl FilterSubject for Same {
        fn field(&self, _name: &FieldName) -> Cow<'_, FieldValue> {
            Cow::Borrowed(&self.0)
        }
    }

    /// The fuel that `filter` takes on a subject with `value` in every field.
    fn fuel_for(filter: &str, value: FieldValue) -> u64 {
        let budget = FilterBudget::new(1_000_000, filter);
        let parsed = rinx_filter::parse_filter(filter).expect("a valid filter");
        assert!(budget.take_entity());
        parsed.matches(&budget.metered(&Same(value)));
        budget.fuel_used()
    }

    #[test]
    fn test_a_filter_pays_for_the_fields_it_reads() {
        let list = || FieldValue::List(vec!["a".to_string(); 4_000]);
        for (filter, value, expected) in [
            ("a == 1", FieldValue::Int(1), 1),
            ("a == 1 and b == 2 and c == 3", FieldValue::Int(1), 1),
            ("a == 1 and b == 1 and c == 1", FieldValue::Int(1), 2),
            ("'z' in a", list(), 501),
            ("'z' in a or 'z' in b", list(), 1_001),
            ("1 == 2 and 'z' in a", list(), 0),
            ("'z' in a", FieldValue::Text("a".repeat(12_800)), 101),
        ] {
            // Given / When / Then
            assert_eq!(fuel_for(filter, value), expected, "{filter}");
        }
    }

    #[test]
    fn test_constants_are_paid_for_each_entity() {
        // Given
        let budget = FilterBudget::new(100, &"1".repeat(320));

        // When
        let entities = (0..1_000).take_while(|_| budget.take_entity()).count();

        // Then — ten steps each, the last of which takes the rest
        assert_eq!(entities, 39);
        assert_eq!(budget.fuel_used(), 100);
    }

    #[test]
    fn test_a_match_is_paid_for_by_the_length_of_its_id() {
        // Given
        let budget = FilterBudget::new(100, "");

        // When
        budget.take_match(&"a".repeat(128));

        // Then
        assert_eq!(budget.fuel_used(), 2);
    }

    #[test]
    fn test_a_subject_has_no_fields_once_nothing_is_left() {
        // Given
        let budget = FilterBudget::new(1, "");
        let subject = Same(FieldValue::Int(1));
        let name = FieldName::new("a").expect("a valid name");

        // When
        let metered = budget.metered(&subject);
        let values = [metered.field(&name), metered.field(&name)];

        // Then
        assert_eq!(*values[0], FieldValue::Int(1));
        assert_eq!(*values[1], FieldValue::Missing);
        assert!(!budget.take_entity());
    }

    #[test]
    fn test_parse_fuel_grows_with_the_filter() {
        // Given / When / Then
        assert_eq!(parse_fuel("id == 1"), 3);
        assert_eq!(parse_fuel(&"a".repeat(1_000)), 500);
    }
}
