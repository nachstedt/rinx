//! The items of a list of `conf.py` that can be read, for what asks about
//! single items and reports nothing of the others.

use rinx_pyconf::{
    BoundValue, EntryValue, ModuleReading, PartialValue, SequenceItem, SequenceKind, Span, Value,
};

use super::conf_eval::{ExecutedValue, executed_partial};
use super::conf_facts::ExecutedValues;
use super::sphinx_conf::{anchor, anchored_partial};

/// What is known of a list or tuple as it is written, whatever changes it
/// afterwards.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct KnownItems {
    /// The items that are literals.
    pub values: Vec<Value>,
    /// Where each part is that is none.
    pub unread: Vec<Span>,
}

/// The items of the list or tuple that `module`, a `conf.py`, binds `name` to, or
/// that running it left there, if it gave `executed`. `None` when it is no such
/// thing, or nothing is known of it.
pub(crate) fn known_items(
    module: &ModuleReading,
    executed: Option<&ExecutedValues>,
    name: &str,
) -> Option<KnownItems> {
    let whole = |value: &Value| {
        let values = value.as_sequence()?.to_vec();
        Some(KnownItems {
            values,
            unread: Vec::new(),
        })
    };
    if let Some(executed) = executed {
        return match executed.get(name)? {
            ExecutedValue::Literal(value) => whole(value),
            ExecutedValue::Unrepresentable(spelling) => {
                let value = executed_partial(spelling)?;
                items_of(&anchored_partial(&value, anchor(module, name)))
            }
        };
    }
    match &module.binding(name)?.value {
        BoundValue::Literal(value) => whole(value),
        BoundValue::Partial { value, .. } => items_of(value),
        BoundValue::Unread(_) => None,
    }
}

/// The items of `value`, if it is a list or a tuple.
fn items_of(value: &PartialValue) -> Option<KnownItems> {
    let PartialValue::Sequence(sequence) = value else {
        return None;
    };
    if sequence.kind == SequenceKind::Set {
        return None;
    }
    let mut known = KnownItems::default();
    for item in &sequence.items {
        match item {
            SequenceItem::One {
                value: EntryValue::Literal(value),
                ..
            } => known.values.push(value.clone()),
            SequenceItem::One { span, .. } | SequenceItem::Unknown(span) => {
                known.unread.push(*span);
            }
        }
    }
    Some(known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::conf_eval::executed_value_for_tests;
    use rinx_pyconf::read_module;

    /// The items that are strings, and the lines of the others.
    fn shown(known: Option<KnownItems>) -> Option<(Vec<String>, Vec<usize>)> {
        let known = known?;
        let texts = known.values.iter().filter_map(Value::as_str);
        Some((
            texts.map(str::to_string).collect(),
            known.unread.iter().map(|span| span.start.line).collect(),
        ))
    }

    #[test]
    fn test_known_items_are_those_that_are_literals() {
        for (value, expected) in [
            ("['a', 'b']", Some((vec!["a", "b"], vec![]))),
            ("('a',\n X,\n *Y)", Some((vec!["a"], vec![2, 3]))),
            ("['a'] + X", Some((vec!["a"], vec![1]))),
            ("{'a', X}", None),
            ("{'a': X}", None),
            ("'a'", None),
            ("X", None),
        ] {
            // Given
            let module = read_module(&format!("x = {value}\n"));

            // When
            let found = shown(known_items(&module, None, "x"));

            // Then
            let expected = expected.map(|(texts, lines): (Vec<&str>, _)| {
                (texts.into_iter().map(str::to_string).collect(), lines)
            });
            assert_eq!(found, expected, "{value}");
        }
    }

    #[test]
    fn test_known_items_are_taken_from_a_run_and_placed_where_the_list_is_bound() {
        // Given
        let module = read_module("\nx = find()\n");
        let executed = ["['a', <B>]", "<C>"].map(|spelling| {
            ExecutedValues::from([("x".to_string(), executed_value_for_tests(spelling))])
        });

        // When
        let [some, none] = executed.map(|it| known_items(&module, Some(&it), "x"));

        // Then
        assert_eq!(shown(some), Some((vec!["a".to_string()], vec![2])));
        assert_eq!(none, None);
    }
}
