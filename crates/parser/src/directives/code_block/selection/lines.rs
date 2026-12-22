//! The lines of a file `.. literalinclude::` shows: Sphinx's `:start-after:`,
//! `:start-at:`, `:end-before:`, `:end-at:` and `:lines:`.
//!
//! The order is that of Sphinx's `LiteralIncludeReader`: the start marker cuts
//! off the lines above it, the end marker is searched in what is left, and
//! `:lines:` counts within the result. Markers match whole lines.
//!
//! Line numbers in this module are **1-based**, the way an author counts them
//! and the way [`SelectedLines::first_line`] must report them for
//! `:lineno-match:`.

use std::num::NonZeroU32;
use std::ops::{Range, RangeInclusive};

use rinx_ast::{Diagnostic, DiagnosticCode, Span};

use super::report::{report_empty_selection, report_missing_marker};
use crate::diagnostics::Diagnostics;
use crate::directives::code_block::line_range::parse_line_range;

/// The lines a directive selected out of a file, and where they started.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::directives) struct SelectedLines {
    /// The selected lines, joined with `\n` and with no trailing newline.
    pub text: String,
    /// The 1-based number, *in the file*, of the first selected line, or
    /// `None` when the selection is not one contiguous run.
    ///
    /// `:lineno-match:` is the only consumer, and a discontinuous selection is
    /// exactly the case it cannot serve — see
    /// [`DiagnosticCode::LiteralIncludeLinenoMatchUnusable`].
    pub first_line: Option<NonZeroU32>,
}

/// The selection options of a `.. literalinclude::`, as written.
///
/// Nothing is validated until [`Self::apply`], which is the only place the
/// file's actual contents are known and so the only place "line 40 of a
/// 12-line file" can be detected.
#[derive(Default)]
pub(in crate::directives) struct LineSelection {
    /// `:lines:` — a comma-separated list of numbers and `3-5` ranges,
    /// either end of which may be left open (`3-`, `-5`), 1-based.
    pub lines: Option<String>,
    /// `:start-after:` — begin *after* the line containing this text.
    pub start_after: Option<String>,
    /// `:end-before:` — end *before* the line containing this text.
    pub end_before: Option<String>,
    /// `:start-at:` — begin *at* the line containing this text.
    pub start_at: Option<String>,
    /// `:end-at:` — end *after* the line containing this text.
    pub end_at: Option<String>,
}

impl LineSelection {
    /// Whether no selection option was written at all.
    pub(in crate::directives) const fn is_empty(&self) -> bool {
        self.lines.is_none()
            && self.start_after.is_none()
            && self.end_before.is_none()
            && self.start_at.is_none()
            && self.end_at.is_none()
    }

    /// Applies this selection to `file`, reporting whatever made it fail.
    ///
    /// Returns `None` when nothing could be selected, having already pushed a
    /// diagnostic; the caller degrades the directive rather than emitting an
    /// empty block. `span` is the directive's own, since the file's lines have
    /// no position in the document being parsed.
    pub(in crate::directives) fn apply(
        &self,
        file: &str,
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<SelectedLines> {
        let all: Vec<&str> = file.lines().collect();
        let region = self.marked_region(file, &all, directive, diagnostics, span)?;
        if region.is_empty() {
            report_empty_selection(all.len(), directive, diagnostics, span);
            return None;
        }
        let marked = &all[region.clone()];
        let Some(written) = &self.lines else {
            return Some(SelectedLines {
                text: marked.join("\n"),
                first_line: line_number(region.start),
            });
        };
        let ranges = parse_line_list(written, marked.len(), directive, diagnostics, span)?;
        report_lines_past_the_end(
            &ranges,
            marked.len(),
            marked.len() < all.len(),
            directive,
            diagnostics,
            span,
        );
        let kept: Vec<&str> = ranges
            .iter()
            .flat_map(|range| *range.start()..=(*range.end()).min(marked.len()))
            .map(|number| marked[number - 1])
            .collect();
        if kept.is_empty() {
            // Every line named is past the end, which has been reported.
            return None;
        }
        Some(SelectedLines {
            text: kept.join("\n"),
            first_line: if is_one_run(&ranges) {
                line_number(region.start + ranges[0].start() - 1)
            } else {
                None
            },
        })
    }

    /// The 0-based, end-exclusive range of the lines between the markers, or
    /// `None` for a marker that was not found, having reported it.
    fn marked_region(
        &self,
        file: &str,
        all: &[&str],
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<Range<usize>> {
        let mut find = |from: usize, needle: &str, option: &str| {
            let found = all.iter().skip(from).position(|line| line.contains(needle));
            if found.is_none() {
                report_missing_marker(file, needle, option, directive, diagnostics, span);
            }
            found.map(|index| from + index)
        };

        let start = if let Some(needle) = &self.start_after {
            // *After* the matching line, so the marker itself stays out.
            find(0, needle, ":start-after:")? + 1
        } else if let Some(needle) = &self.start_at {
            find(0, needle, ":start-at:")?
        } else {
            0
        };
        if start >= all.len() {
            return Some(start..start);
        }

        let end = if let Some(needle) = &self.end_before {
            // Sphinx passes over a match on the first line, which would leave
            // nothing: `:start-at: MARK` pairs with `:end-before: MARK`.
            find(start + 1, needle, ":end-before:")?
        } else if let Some(needle) = &self.end_at {
            find(start, needle, ":end-at:")? + 1
        } else {
            all.len()
        };
        Some(start..end)
    }
}

/// The 1-based number of the line at a 0-based index.
fn line_number(index: usize) -> Option<NonZeroU32> {
    NonZeroU32::new(u32::try_from(index + 1).unwrap_or(u32::MAX))
}

/// Whether the ranges, in the order written, name one run of lines without a
/// gap, a repetition or a step back.
fn is_one_run(ranges: &[RangeInclusive<usize>]) -> bool {
    ranges
        .windows(2)
        .all(|pair| pair[0].end().checked_add(1) == Some(*pair[1].start()))
}

/// Reports the first line `:lines:` names past the `total` there are, if any.
/// As in Sphinx, the lines that do exist are still shown.
///
/// `marked` is whether a marker narrowed the file, so that `total` is not a
/// number the author reads off the file.
fn report_lines_past_the_end(
    ranges: &[RangeInclusive<usize>],
    total: usize,
    marked: bool,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) {
    let Some(past) = ranges.iter().find(|range| *range.end() > total) else {
        return;
    };
    let line = (*past.start()).max(total + 1);
    let counted = if marked {
        "the part of the file the markers select"
    } else {
        "the file"
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeInvalidLineRange,
        format!("{directive}: :lines: names line {line}, but {counted} has {total}"),
        span,
    ));
}

/// Reads a `:lines:` value into ranges of 1-based line numbers, in the order
/// written.
///
/// Order is kept rather than sorted, and duplicates are kept too, because
/// `:lines: 5,1` is a request to show line 5 then line 1 — unlike
/// `:emphasize-lines:`, which decorates lines the block already has and so
/// normalizes.
fn parse_line_list(
    written: &str,
    total: usize,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<Vec<RangeInclusive<usize>>> {
    let mut ranges = Vec::new();
    for part in written.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let range = match parse_line_range(part, total) {
            Ok(range) => range,
            Err(problem) => {
                diagnostics.push(Diagnostic::at(
                    DiagnosticCode::IncludeInvalidLineRange,
                    format!("{directive}: :lines: entry '{part}' {problem}"),
                    span,
                ));
                return None;
            }
        };
        ranges.push(range);
    }
    if ranges.is_empty() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::IncludeInvalidLineRange,
            format!("{directive}: :lines: names no lines"),
            span,
        ));
        return None;
    }
    Some(ranges)
}

#[cfg(test)]
mod line_tests;
#[cfg(test)]
mod marker_tests;
