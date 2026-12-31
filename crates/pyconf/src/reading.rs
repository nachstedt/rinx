//! What reading a module found: the names it binds, and what it binds them
//! to as far as that can be told without running it.

use std::collections::BTreeMap;

use crate::position::Span;
use crate::token::SyntaxError;
use crate::value::Value;

/// What [`read_module`](crate::read_module) found in one module.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModuleReading {
    /// Every name the module binds at its top level, by name.
    pub bindings: BTreeMap<String, Binding>,
    /// Every `from … import *`, which may bind any name at all.
    pub wildcard_imports: Vec<Span>,
    /// Why the module could not be read to its end, if it could not. What
    /// was read before stands.
    pub error: Option<SyntaxError>,
}

impl ModuleReading {
    /// What the module binds `name` to, if it binds it.
    #[must_use]
    pub fn binding(&self, name: &str) -> Option<&Binding> {
        self.bindings.get(name)
    }
}

/// One name's last top-level binding, and what the module does to it
/// afterwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    /// Where the name is bound: the target of its assignment.
    pub target: Span,
    pub value: BoundValue,
    /// Every statement after the binding that may change the value without
    /// rebinding the name at the top level — `+=`, `.append(…)`, an item
    /// assigned, an assignment inside an `if` — none of which the reader
    /// applies.
    pub modifications: Vec<Span>,
}

/// The value of an entry of a dict display, or an item of a list, tuple or set.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryValue {
    /// A literal, read.
    Literal(Value),
    /// A call with nothing but literals, by position: `datetime.date(2026, 1, 2)`.
    Call {
        /// The name that is called, with its dots.
        name: String,
        arguments: Vec<Value>,
    },
    /// A display that is no literal as a whole.
    Partial(PartialValue),
    /// Anything else.
    Unread,
}

/// What could be read of a display that is no literal as a whole.
#[derive(Debug, Clone, PartialEq)]
pub enum PartialValue {
    Dict(PartialDict),
    Sequence(PartialSequence),
}

/// A dict display of which not every key and value is a literal: what could be
/// read of it, and where it has more.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartialDict {
    /// The entries whose key is a literal, whatever the value is.
    pub entries: Vec<(Value, EntryValue)>,
    /// Each entry of which the keys are not known: one with a computed key, or
    /// a `**mapping`, which may also replace the entries before it.
    pub unknown: Vec<Span>,
}

/// A list, tuple or set display of which not every item is a literal, or a list
/// or tuple joined with `+` to what is none: what could be read of it, and where
/// it has more.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialSequence {
    pub kind: SequenceKind,
    /// In the order written. There is one at least that is no literal.
    pub items: Vec<SequenceItem>,
}

/// Which kind of display a [`PartialSequence`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceKind {
    List,
    Tuple,
    Set,
}

/// One part of a [`PartialSequence`].
#[derive(Debug, Clone, PartialEq)]
pub enum SequenceItem {
    /// One item, whatever could be read of it.
    One { value: EntryValue, span: Span },
    /// Any number of items that are not known: `*others`, or what is joined with
    /// `+`.
    Unknown(Span),
}

/// What a name is bound to.
#[derive(Debug, Clone, PartialEq)]
pub enum BoundValue {
    /// A literal, read.
    Literal(Value),
    /// A display that is no literal as a whole —
    /// `{"source": (SOURCE_URI, "%s")}` or `["_build", VENV]` — over the source
    /// range that binds it.
    Partial { value: PartialValue, span: Span },
    /// Anything else — a computed value, an import, a function, a value
    /// bound only on some paths — over the source range that binds it.
    Unread(Span),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::Position;

    #[test]
    fn test_binding_finds_a_name_by_its_spelling() {
        // Given
        let span = Span {
            start: Position::START,
            end: Position::START,
        };
        let mut reading = ModuleReading::default();
        reading.bindings.insert(
            "project".to_string(),
            Binding {
                target: span,
                value: BoundValue::Unread(span),
                modifications: Vec::new(),
            },
        );

        // When / Then
        assert!(reading.binding("project").is_some());
        assert!(reading.binding("Project").is_none());
    }
}
