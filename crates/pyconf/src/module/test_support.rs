//! What the reader's tests ask of a reading.

use crate::reading::{BoundValue, ModuleReading, PartialValue};
use crate::value::ValueKind;

pub(super) use super::read_module;

/// The literal `name` is bound to, if it is bound to one.
pub(super) fn literal(reading: &ModuleReading, name: &str) -> Option<ValueKind> {
    match &reading.binding(name)?.value {
        BoundValue::Literal(value) => Some(value.kind.clone()),
        BoundValue::Partial { .. } | BoundValue::Unread(_) => None,
    }
}

/// The keys that are literals of the dict display `name` is bound to, when not
/// all of it is one.
pub(super) fn dict_keys(reading: &ModuleReading, name: &str) -> Option<Vec<ValueKind>> {
    match &reading.binding(name)?.value {
        BoundValue::Partial {
            value: PartialValue::Dict(dict),
            ..
        } => Some(
            dict.entries
                .iter()
                .map(|(key, _)| key.kind.clone())
                .collect(),
        ),
        _ => None,
    }
}

/// Whether `name` is bound to something the reader did not read.
pub(super) fn is_unread(reading: &ModuleReading, name: &str) -> bool {
    matches!(
        reading.binding(name).map(|binding| &binding.value),
        Some(BoundValue::Unread(_))
    )
}

/// The lines of the statements modifying `name` after its binding.
pub(super) fn modification_lines(reading: &ModuleReading, name: &str) -> Vec<usize> {
    reading.binding(name).map_or_else(Vec::new, |binding| {
        binding
            .modifications
            .iter()
            .map(|span| span.start.line)
            .collect()
    })
}

/// The string `text` as a literal's kind.
pub(super) fn string(text: &str) -> ValueKind {
    ValueKind::Str(text.to_string())
}
