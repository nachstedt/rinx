//! The enumerated-list item loop: recognizing each item, collecting its
//! body, and deciding when the list ends.

use crate::blocks::indented_block::{IndentedBlock, report_missing_blank_line};
use crate::blocks::written_extent;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::section_levels::SectionLevels;
use rinx_ast::{
    Diagnostic, DiagnosticCode, Enumerator, EnumeratorFormat, EnumeratorSequence, ListItem, Node,
};

use super::diagnostics::diagnose_unrecognised_list;
use super::format::{EnumeratorMatch, detect_enumerator, is_enumerated_list_item};

/// State the item loop carries between items of one enumerated list.
struct ListState {
    start: Enumerator,
    list_indent: usize,
    format: EnumeratorFormat,
    sequence: EnumeratorSequence,
    last_ordinal: u32,
    /// Set once a `#` item has been seen. docutils refuses to mix an explicit
    /// enumerator back in after that, so this ends the list.
    auto_engaged: bool,
}

impl ListState {
    /// Whether `candidate` continues this list, or breaks it so a new one
    /// starts. Mirrors docutils' `EnumeratedList.enumerator` guard.
    fn accepts(&self, candidate: &EnumeratorMatch, enumerator: Enumerator) -> bool {
        if candidate.item_indent != self.list_indent || enumerator.format() != self.format {
            return false;
        }
        if candidate.is_auto {
            return true;
        }
        !self.auto_engaged
            && enumerator.sequence() == self.sequence
            && enumerator.ordinal() == self.last_ordinal + 1
    }
}

/// Parses an enumerated list starting at `lines[start_i]`.
///
/// Returns the number of lines consumed and the list node, or `None` when the
/// line does not open a list.
pub(crate) fn try_parse_enumerated_list(
    lines: &[&str],
    start_i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let mut items: Vec<ListItem> = Vec::new();
    let mut state: Option<ListState> = None;
    let mut i = start_i;

    while i < lines.len() {
        let line = lines[i].trim_end();
        if line.trim().is_empty() {
            break;
        }

        let expected = state.as_ref().map(|s| s.sequence);
        let Some(candidate) = detect_enumerator(line, expected) else {
            break;
        };
        let Some(enumerator) = candidate.enumerator else {
            break;
        };
        if let Some(state) = state.as_ref()
            && !state.accepts(&candidate, enumerator)
        {
            break;
        }
        // Checked before the item is consumed, so a line that turns out to be
        // prose is left for `parse_blocks` to re-dispatch as a paragraph.
        if !is_enumerated_list_item(lines, i, &candidate, enumerator) {
            if state.is_none() {
                diagnose_unrecognised_list(lines, i, &candidate, enumerator, diagnostics, ctx);
            }
            break;
        }

        let body = match candidate.body_indent {
            Some(column) => IndentedBlock::aligned_with(lines, i, column),
            None => IndentedBlock::after_marker(lines, i, candidate.item_indent, None),
        };
        items.push(ListItem {
            checkbox: None,
            nodes: body.parse(section_levels, diagnostics, ctx),
            block: ctx.record_block_lines(written_extent(lines, i, body.end - i, ctx)),
        });
        i = body.end;

        state = Some(match state {
            None => ListState {
                start: enumerator,
                list_indent: candidate.item_indent,
                format: enumerator.format(),
                sequence: enumerator.sequence(),
                last_ordinal: enumerator.ordinal(),
                auto_engaged: candidate.is_auto,
            },
            Some(mut state) => {
                state.last_ordinal += 1;
                state.auto_engaged |= candidate.is_auto;
                state
            }
        });
    }

    let state = state?;

    if state.start.ordinal() != 1 {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::ListEnumeratedStartNotOne,
            format!(
                "Enumerated list start value not ordinal-1: \"{}\" (ordinal {})",
                state.start.marker_text(),
                state.start.ordinal()
            ),
            ctx.line_span(start_i, lines[start_i]),
        ));
    }
    report_missing_blank_line(
        DiagnosticCode::ListEnumeratedNoBlankLine,
        "Enumerated list",
        lines,
        i,
        diagnostics,
        ctx,
    );

    Some((
        i - start_i,
        Node::EnumeratedList {
            start: state.start,
            items,
            classes: Vec::new(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_state_accepts_only_a_consecutive_enumerator() {
        // Given a list established as arabic, period, at ordinal one
        let first =
            Enumerator::new(EnumeratorSequence::Arabic, EnumeratorFormat::Period, 1).unwrap();
        let state = ListState {
            start: first,
            list_indent: 0,
            format: EnumeratorFormat::Period,
            sequence: EnumeratorSequence::Arabic,
            last_ordinal: 1,
            auto_engaged: false,
        };
        let candidate = |line: &str| detect_enumerator(line, Some(EnumeratorSequence::Arabic));

        // When offering it candidates
        // Then only the consecutive one in the same format and indent continues
        let next = candidate("2. b").unwrap();
        assert!(state.accepts(&next, next.enumerator.unwrap()));

        let skipped = candidate("3. c").unwrap();
        assert!(!state.accepts(&skipped, skipped.enumerator.unwrap()));

        let reformatted = candidate("2) b").unwrap();
        assert!(!state.accepts(&reformatted, reformatted.enumerator.unwrap()));

        let indented = candidate("  2. b").unwrap();
        assert!(!state.accepts(&indented, indented.enumerator.unwrap()));
    }

    #[test]
    fn test_list_state_stops_accepting_explicit_enumerators_once_auto_is_engaged() {
        // Given a list that has seen a `#` item
        let first =
            Enumerator::new(EnumeratorSequence::Arabic, EnumeratorFormat::Period, 1).unwrap();
        let state = ListState {
            start: first,
            list_indent: 0,
            format: EnumeratorFormat::Period,
            sequence: EnumeratorSequence::Arabic,
            last_ordinal: 1,
            auto_engaged: true,
        };

        // When offering it an explicit enumerator and another auto one
        let explicit = detect_enumerator("2. b", Some(EnumeratorSequence::Arabic)).unwrap();
        let auto = detect_enumerator("#. b", Some(EnumeratorSequence::Arabic)).unwrap();

        // Then only the auto one continues the list
        assert!(!state.accepts(&explicit, explicit.enumerator.unwrap()));
        assert!(state.accepts(&auto, auto.enumerator.unwrap()));
    }
}
