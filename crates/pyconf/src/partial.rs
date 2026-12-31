//! Reading what is a literal of a dict, list, tuple or set that is none as a
//! whole.

use std::collections::BTreeSet;

use crate::literal::{read_arguments, read_literal};
use crate::module::{is_closing, is_opening, split_top_level, statement_span, top_level_positions};
use crate::reading::{
    EntryValue, PartialDict, PartialSequence, PartialValue, SequenceItem, SequenceKind,
};
use crate::token::{Token, TokenKind};
use crate::value::{Entries, ValueKind};

/// The operators that bind less than `+`, and `-`, which joins no lists: an
/// operand with one of them is not what is added.
const LOOSER_THAN_PLUS: &[&str] = &[
    "|", "&", "^", "<<", ">>", "<", ">", "<=", ">=", "==", "!=", ":=", "-",
];

/// The same, of those that are words.
const LOOSER_WORDS: &[&str] = &["if", "else", "and", "or", "not", "in", "is", "lambda"];

/// The display `tokens` spell, no literal as a whole, as far as it can be read, or
/// `None` for anything else, and for one in which more than `depth_left` displays
/// nest.
pub(crate) fn read_partial_value(tokens: &[Token], depth_left: usize) -> Option<PartialValue> {
    read_partial_dict(tokens, depth_left)
        .map(PartialValue::Dict)
        .or_else(|| read_partial_sequence(tokens, depth_left).map(PartialValue::Sequence))
}

/// The list, tuple or set that `tokens` spell, as far as it can be read.
fn read_partial_sequence(tokens: &[Token], depth_left: usize) -> Option<PartialSequence> {
    let depth_left = depth_left.checked_sub(1)?;
    if !top_level_positions(tokens, |kind| kind.is_op(",")).is_empty() {
        // A tuple without parentheses.
        return read_items(tokens, SequenceKind::Tuple, depth_left);
    }
    let operands = split_top_level(tokens, "+");
    if operands.len() > 1 {
        return read_joined(&operands, depth_left);
    }
    let (open, rest) = tokens.split_first()?;
    let (close, inner) = rest.split_last()?;
    if !is_balanced(inner) {
        return None;
    }
    let is_pair = |opening, closing| open.kind.is_op(opening) && close.kind.is_op(closing);
    if is_pair("[", "]") {
        read_items(inner, SequenceKind::List, depth_left)
    } else if is_pair("{", "}") {
        read_items(inner, SequenceKind::Set, depth_left)
    } else if is_pair("(", ")") {
        // A tuple if there is a comma, and else what is in the parentheses.
        read_partial_sequence(inner, depth_left)
    } else {
        None
    }
}

/// The sequence of the `kind` with the items that `tokens` spell, or `None` for a
/// comprehension and for the entries of a dict.
fn read_items(tokens: &[Token], kind: SequenceKind, depth_left: usize) -> Option<PartialSequence> {
    let is_no_item = |kind: &TokenKind| {
        // A `lambda` has commas of its own.
        ["for", "lambda"].iter().any(|word| kind.is_name(word))
            || [":", "="].iter().any(|op| kind.is_op(op))
    };
    if !top_level_positions(tokens, is_no_item).is_empty() {
        return None;
    }
    let mut written = split_top_level(tokens, ",");
    if written.last().is_some_and(|item| item.is_empty()) {
        written.pop();
    }
    let mut items = Vec::new();
    // An item is in a set once.
    let mut in_set = BTreeSet::new();
    for item in written {
        let span = statement_span(item)?;
        if item[0].kind.is_op("**") {
            return None;
        }
        if item[0].kind.is_op("*") {
            items.push(SequenceItem::Unknown(span));
            continue;
        }
        let value = read_entry_value(item, depth_left);
        if let (SequenceKind::Set, EntryValue::Literal(value)) = (kind, &value)
            && !in_set.insert(value.identity())
        {
            continue;
        }
        items.push(SequenceItem::One { value, span });
    }
    (!items.is_empty()).then_some(PartialSequence { kind, items })
}

/// The list or tuple that joining `operands` with `+` gives, one of which at least
/// must tell which of the two it is.
fn read_joined(operands: &[&[Token]], depth_left: usize) -> Option<PartialSequence> {
    let mut found = None;
    let mut items = Vec::new();
    for operand in operands {
        let span = statement_span(operand)?;
        let (kind, more) = match read_literal(operand) {
            Some(value) => {
                let (kind, values) = match value.kind {
                    ValueKind::List(values) => (SequenceKind::List, values),
                    ValueKind::Tuple(values) => (SequenceKind::Tuple, values),
                    _ => return None,
                };
                let values = values.into_iter().map(|value| SequenceItem::One {
                    span: value.span,
                    value: EntryValue::Literal(value),
                });
                (kind, values.collect())
            }
            None => match read_partial_sequence(operand, depth_left) {
                Some(sequence) => (sequence.kind, sequence.items),
                None if is_looser_than_plus(operand) => return None,
                None => {
                    items.push(SequenceItem::Unknown(span));
                    continue;
                }
            },
        };
        if kind == SequenceKind::Set || found.is_some_and(|found| found != kind) {
            return None;
        }
        found = Some(kind);
        items.extend(more);
    }
    Some(PartialSequence {
        kind: found?,
        items,
    })
}

/// Whether `operand`, written beside a `+`, has an operator that binds less.
fn is_looser_than_plus(operand: &[Token]) -> bool {
    let is_looser = |kind: &TokenKind| {
        LOOSER_THAN_PLUS.iter().any(|op| kind.is_op(op))
            || LOOSER_WORDS.iter().any(|word| kind.is_name(word))
    };
    !top_level_positions(operand, is_looser).is_empty()
}

/// The dict display `tokens` spell, as far as it can be read, or `None` for
/// anything else: no dict display, an empty one, a comprehension, or one in which
/// more than `depth_left` displays nest.
fn read_partial_dict(tokens: &[Token], depth_left: usize) -> Option<PartialDict> {
    let depth_left = depth_left.checked_sub(1)?;
    let (open, rest) = tokens.split_first()?;
    let (close, inner) = rest.split_last()?;
    if !open.kind.is_op("{") || !close.kind.is_op("}") || !is_balanced(inner) {
        return None;
    }
    let mut written = split_top_level(inner, ",");
    if written.last().is_some_and(|entry| entry.is_empty()) {
        written.pop();
    }
    let mut entries = Entries::new();
    let mut unknown = Vec::new();
    for entry in written {
        let span = statement_span(entry)?;
        if entry[0].kind.is_op("**") {
            unknown.push(span);
            continue;
        }
        if !top_level_positions(entry, |kind| kind.is_name("for")).is_empty() {
            return None;
        }
        let colon = entry_colon(entry)?;
        if colon + 1 == entry.len() {
            return None;
        }
        match read_literal(&entry[..colon]) {
            Some(key) => entries.insert(key, read_entry_value(&entry[colon + 1..], depth_left)),
            None => unknown.push(span),
        }
    }
    let entries = entries.into_vec();
    let is_empty = entries.is_empty() && unknown.is_empty();
    (!is_empty).then_some(PartialDict { entries, unknown })
}

/// Where the colon behind the key of `entry` stands: a `lambda` in the key has
/// one of its own.
fn entry_colon(entry: &[Token]) -> Option<usize> {
    let mut lambdas = 0_usize;
    let marks = top_level_positions(entry, |kind| kind.is_op(":") || kind.is_name("lambda"));
    marks.into_iter().find(|&index| {
        if entry[index].kind.is_name("lambda") {
            lambdas += 1;
            return false;
        }
        let is_of_lambda = lambdas > 0;
        lambdas = lambdas.saturating_sub(1);
        !is_of_lambda
    })
}

/// The value of an entry that `tokens` spell, or of an item, in which
/// `depth_left` more displays may nest.
fn read_entry_value(tokens: &[Token], depth_left: usize) -> EntryValue {
    read_literal(tokens)
        .map(EntryValue::Literal)
        .or_else(|| read_call(tokens))
        .or_else(|| read_partial_value(tokens, depth_left).map(EntryValue::Partial))
        .unwrap_or(EntryValue::Unread)
}

/// The call `tokens` spell: a name with its dots, then literals in parentheses.
fn read_call(tokens: &[Token]) -> Option<EntryValue> {
    let open = tokens.iter().position(|token| token.kind.is_op("("))?;
    let callee = &tokens[..open];
    let mut name = String::new();
    for (index, token) in callee.iter().enumerate() {
        match &token.kind {
            TokenKind::Name(part) if index % 2 == 0 => name.push_str(part),
            TokenKind::Op(".") if index % 2 == 1 => name.push('.'),
            _ => return None,
        }
    }
    if callee.len().is_multiple_of(2) {
        return None;
    }
    let arguments = read_arguments(&tokens[open + 1..])?;
    Some(EntryValue::Call { name, arguments })
}

/// Whether every bracket `tokens` open they close, and none they close is
/// opened before them.
fn is_balanced(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for token in tokens {
        if is_opening(&token.kind) {
            depth += 1;
        } else if is_closing(&token.kind) {
            let Some(shallower) = depth.checked_sub(1) else {
                return false;
            };
            depth = shallower;
        }
    }
    depth == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_module;
    use crate::reading::BoundValue;

    /// What is read of `value`: `?` for an item that is not known, `*` for any
    /// number of them, and `!` for no sequence at all.
    fn shown(value: &str) -> String {
        let reading = read_module(&format!("x = {value}\n"));
        match &reading.binding("x").expect("a binding").value {
            BoundValue::Partial { value, .. } => shown_partial(value),
            BoundValue::Literal(_) => "literal".to_string(),
            BoundValue::Unread(_) => "!".to_string(),
        }
    }

    fn shown_partial(value: &PartialValue) -> String {
        let sequence = match value {
            PartialValue::Sequence(sequence) => sequence,
            PartialValue::Dict(dict) => return format!("dict {}", dict.entries.len()),
        };
        let items = sequence.items.iter().map(|item| match item {
            SequenceItem::Unknown(_) => "*".to_string(),
            SequenceItem::One { value, .. } => match value {
                EntryValue::Literal(value) => value.as_str().unwrap_or("literal").to_string(),
                EntryValue::Call { name, .. } => format!("{name}()"),
                EntryValue::Partial(value) => shown_partial(value),
                EntryValue::Unread => "?".to_string(),
            },
        });
        let items = items.collect::<Vec<_>>().join(" ");
        match sequence.kind {
            SequenceKind::List => format!("[{items}]"),
            SequenceKind::Tuple => format!("({items})"),
            SequenceKind::Set => format!("{{{items}}}"),
        }
    }

    #[test]
    fn test_a_list_tuple_or_set_is_read_as_far_as_it_can() {
        for (value, expected) in [
            ("['a', X]", "[a ?]"),
            ("['a', X + '/*', 'b',]", "[a ? b]"),
            ("('a', f(1))", "(a f())"),
            ("'a', X", "(a ?)"),
            ("X,", "(?)"),
            ("{'a', X, 'a'}", "{a ?}"),
            ("['a', *X, 2 ** n]", "[a * ?]"),
            ("{*X, 'a'}", "{* a}"),
            ("[X]", "[?]"),
            ("[['a', X], {'k': X}, ('b')]", "[[a ?] dict 1 b]"),
            ("(['a', X])", "[a ?]"),
            ("[{'a', X}]", "[{a ?}]"),
        ] {
            assert_eq!(shown(value), expected, "{value}");
        }
    }

    #[test]
    fn test_joined_lists_are_read_as_far_as_they_can() {
        for (value, expected) in [
            ("['a'] + X", "[a *]"),
            ("X + ['a'] + f(1) + ['b', Y]", "[* a * b ?]"),
            ("('a',) + X", "(a *)"),
            ("[] + X", "[*]"),
            ("['a'] + (X + ['b'])", "[a * b]"),
            ("['a'] * 2 + ['b']", "[* b]"),
            ("['a'] + X, 'b'", "([a *] b)"),
        ] {
            assert_eq!(shown(value), expected, "{value}");
        }
    }

    #[test]
    fn test_what_is_no_list_for_certain_is_not_read() {
        for value in [
            "X",
            "X + Y",
            "X + 'a'",
            "1 + X",
            "(X)",
            "['a' for x in y]",
            "{x for x in y}",
            "['a'][X]",
            "['a', X] if y else []",
            "['a'] + X if y else []",
            "['a'] + X or []",
            "['a'] + ('b',)",
            "{'a'} + X",
            "[lambda a, b: a, 'c']",
            "{'a', **X}",
            "{'a': 1, X}",
            "{'a', 'b': 1}",
            "['a', X].copy()",
            "sorted(['a', X])",
            "['a',, X]",
        ] {
            assert_eq!(shown(value), "!", "{value}");
        }
    }

    #[test]
    fn test_displays_nest_no_deeper_than_literals() {
        // Given
        let nested = |depth: usize| format!("{}X{}", "[".repeat(depth), "]".repeat(depth));

        // When / Then
        assert_eq!(shown(&nested(3)), "[[[?]]]");
        assert_eq!(shown(&nested(150)), nested(100).replace('X', "?"));
    }
}
