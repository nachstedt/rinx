//! Choosing which part of a file a directive splices in.
//!
//! `.. include::` and `.. literalinclude::` both read a whole file and then
//! keep a part of it, and they spell that choice in overlapping vocabularies:
//! docutils' `:start-line:`/`:end-line:`/`:start-after:`/`:end-before:` on the
//! first, Sphinx's `:lines:`/`:start-at:`/`:end-at:` added on the second. The
//! two are one operation over a list of lines, so they are implemented once
//! here rather than twice.
//!
//! Every way of selecting nothing is diagnosed rather than yielding an empty
//! block. A `:start-after:` whose text was never found is a typo in the
//! document nine times out of ten, and a directive that answered it with
//! silence would leave the author looking at a page with a section quietly
//! missing.
//!
//! Line numbers in this module are **1-based**, the way an author counts them
//! and the way [`SelectedText::first_line`] must report them for
//! `:lineno-match:`. The `:start-line:`/`:end-line:` options are the exception
//! docutils made — they are 0-based indices — and that conversion happens at
//! the edge, in [`Selection::apply`], so nothing downstream has to remember it.

use std::num::NonZeroU32;

use rinx_ast::{Diagnostic, DiagnosticCode, Span};

use crate::diagnostics::Diagnostics;

/// The text a directive selected out of a file, and where it started.
pub(in crate::directives) struct SelectedText {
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

/// What a directive asked to take out of the file it named.
///
/// Every field is the raw option as written; nothing is validated until
/// [`Self::apply`], which is the only place the file's actual contents are
/// known and so the only place "line 40 of a 12-line file" can be detected.
#[derive(Default)]
pub(in crate::directives) struct Selection {
    /// `:lines:` — a comma-separated list of numbers and `3-5` ranges,
    /// either end of which may be left open (`3-`, `-5`), 1-based, as written.
    pub lines: Option<String>,
    /// `:start-line:` — a **0-based** index; the line at it is included.
    pub start_line: Option<usize>,
    /// `:end-line:` — a **0-based** index; the line at it is *excluded*.
    pub end_line: Option<usize>,
    /// `:start-after:` — begin *after* the line containing this text.
    pub start_after: Option<String>,
    /// `:end-before:` — end *before* the line containing this text.
    pub end_before: Option<String>,
    /// `:start-at:` — begin *at* the line containing this text.
    pub start_at: Option<String>,
    /// `:end-at:` — end *after* the line containing this text.
    pub end_at: Option<String>,
}

impl Selection {
    /// Whether any selection option was written at all.
    pub(in crate::directives) const fn is_empty(&self) -> bool {
        self.lines.is_none()
            && self.start_line.is_none()
            && self.end_line.is_none()
            && self.start_after.is_none()
            && self.end_before.is_none()
            && self.start_at.is_none()
            && self.end_at.is_none()
    }

    /// Applies this selection to `text`, reporting whatever made it fail.
    ///
    /// Returns `None` when nothing could be selected, having already pushed a
    /// diagnostic; the caller degrades the directive rather than emitting an
    /// empty block. `span` is the directive's own, since the file's lines have
    /// no position in the document being parsed.
    ///
    /// Order matches Sphinx's `LiteralIncludeReader`: the line-addressed
    /// options narrow first, then the text-addressed ones search what is left.
    /// That order is observable — a `:start-after:` after a `:lines: 10-20`
    /// searches only those eleven lines — so it is part of the contract.
    pub(in crate::directives) fn apply(
        &self,
        text: &str,
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<SelectedText> {
        let all: Vec<&str> = text.lines().collect();
        let total = all.len();

        let (kept, first_line, contiguous) =
            self.select_lines(&all, directive, diagnostics, span)?;
        let (kept, first_line) =
            self.apply_text_bounds(&kept, first_line, directive, diagnostics, span)?;

        if kept.is_empty() {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::IncludeEmptySelection,
                format!(
                    "{directive}: the selection options match no lines of the file, \
                     which has {total}"
                ),
                span,
            ));
            return None;
        }

        Some(SelectedText {
            text: kept.join("\n"),
            first_line: if contiguous {
                NonZeroU32::new(u32::try_from(first_line).unwrap_or(u32::MAX))
            } else {
                None
            },
        })
    }

    /// Applies `:lines:` or `:start-line:`/`:end-line:`, whichever was
    /// written, yielding the surviving lines, the 1-based number of the first
    /// of them, and whether they are one contiguous run.
    fn select_lines<'a>(
        &self,
        all: &[&'a str],
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<(Vec<&'a str>, usize, bool)> {
        let total = all.len();
        if let Some(written) = &self.lines {
            let numbers = parse_line_list(written, total, directive, diagnostics, span)?;
            let mut kept = Vec::new();
            for number in &numbers {
                let Some(line) = all.get(number - 1) else {
                    diagnostics.push(Diagnostic::at(
                        DiagnosticCode::IncludeInvalidLineRange,
                        format!(
                            "{directive}: :lines: names line {number}, but the file has {total}"
                        ),
                        span,
                    ));
                    return None;
                };
                kept.push(*line);
            }
            let first = numbers.first().copied().unwrap_or(1);
            let contiguous = numbers.windows(2).all(|pair| pair[1] == pair[0] + 1);
            return Some((kept, first, contiguous));
        }

        // docutils' 0-based, end-exclusive pair.
        let start = self.start_line.unwrap_or(0);
        let end = self.end_line.unwrap_or(total);
        if start > total {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::IncludeInvalidLineRange,
                format!(
                    "{directive}: :start-line: {start} is past the end of the file, \
                     which has {total} line(s)"
                ),
                span,
            ));
            return None;
        }
        if end < start {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::IncludeInvalidLineRange,
                format!("{directive}: :end-line: {end} is before :start-line: {start}"),
                span,
            ));
            return None;
        }
        let end = end.min(total);
        Some((all[start..end].to_vec(), start + 1, true))
    }

    /// Applies the text-addressed bounds to an already-narrowed run of lines.
    fn apply_text_bounds<'a>(
        &self,
        lines: &[&'a str],
        first_line: usize,
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<(Vec<&'a str>, usize)> {
        let mut start = 0;
        let mut end = lines.len();

        if let Some(needle) = &self.start_after {
            // *After* the matching line, so the marker itself stays out.
            start = find_line(lines, needle, directive, ":start-after:", diagnostics, span)? + 1;
        } else if let Some(needle) = &self.start_at {
            start = find_line(lines, needle, directive, ":start-at:", diagnostics, span)?;
        }

        if let Some(needle) = &self.end_before {
            end = find_line(lines, needle, directive, ":end-before:", diagnostics, span)?;
        } else if let Some(needle) = &self.end_at {
            end = find_line(lines, needle, directive, ":end-at:", diagnostics, span)? + 1;
        }

        // A start past the end is not an error in itself — it is the empty
        // selection the caller diagnoses, with a message that names the file's
        // real size rather than an index the author never wrote.
        let (start, end) = (start.min(lines.len()), end.min(lines.len()));
        if start >= end {
            return Some((Vec::new(), first_line + start));
        }
        Some((lines[start..end].to_vec(), first_line + start))
    }
}

/// The index of the first line containing `needle`, reported if there is none.
fn find_line(
    lines: &[&str],
    needle: &str,
    directive: &str,
    option: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<usize> {
    let found = lines.iter().position(|line| line.contains(needle));
    if found.is_none() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::IncludeTextNotFound,
            format!("{directive}: {option} text '{needle}' appears nowhere in the file"),
            span,
        ));
    }
    found
}

/// Expands a `:lines:` value into 1-based line numbers, in the order written.
///
/// Order is kept rather than sorted, and duplicates are kept too, because
/// `:lines: 5,1` is a request to show line 5 then line 1 — unlike
/// `:emphasize-lines:`, which decorates lines the block already has and so
/// normalizes.
///
/// A range may leave either end open, as Sphinx's `parselinenos` allows: `-5`
/// starts at line 1 and `3-` runs to the file's `total` lines. An open end
/// never falls below its start, so `9-` on a 5-line file names line 9, which
/// the caller then reports as past the end, as Sphinx does.
fn parse_line_list(
    written: &str,
    total: usize,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<Vec<usize>> {
    let mut numbers = Vec::new();
    for part in written.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let expanded = match part.split_once('-') {
            Some((first, last)) => {
                let (first, last) = (first.trim(), last.trim());
                if first.is_empty() && last.is_empty() {
                    diagnostics.push(Diagnostic::at(
                        DiagnosticCode::IncludeInvalidLineRange,
                        format!("{directive}: :lines: range '{part}' names neither end"),
                        span,
                    ));
                    return None;
                }
                let first = if first.is_empty() {
                    1
                } else {
                    parse_line_number(first, part, directive, diagnostics, span)?
                };
                let last = if last.is_empty() {
                    first.max(total)
                } else {
                    parse_line_number(last, part, directive, diagnostics, span)?
                };
                if last < first {
                    diagnostics.push(Diagnostic::at(
                        DiagnosticCode::IncludeInvalidLineRange,
                        format!("{directive}: :lines: range '{part}' ends before it begins"),
                        span,
                    ));
                    return None;
                }
                (first..=last).collect()
            }
            None => vec![parse_line_number(part, part, directive, diagnostics, span)?],
        };
        numbers.extend(expanded);
    }
    if numbers.is_empty() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::IncludeInvalidLineRange,
            format!("{directive}: :lines: names no lines"),
            span,
        ));
        return None;
    }
    Some(numbers)
}

/// One line number from a `:lines:` value: a positive integer, since line zero
/// is not a thing an author can mean.
fn parse_line_number(
    text: &str,
    part: &str,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<usize> {
    let Ok(number) = text.trim().parse::<NonZeroU32>() else {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::IncludeInvalidLineRange,
            format!("{directive}: :lines: entry '{part}' is not a positive line number"),
            span,
        ));
        return None;
    };
    Some(number.get() as usize)
}

/// Accepts only the encodings that are UTF-8 or a subset of it.
///
/// The same narrowing `.. csv-table::`'s `:encoding:` already makes, and for
/// the same reason: this build reads files as UTF-8, so claiming to honour
/// `latin-1` would mean silently mis-decoding it. Reported rather than
/// ignored, so an author who needs another encoding learns it here.
pub(in crate::directives) fn check_encoding(
    encoding: Option<&str>,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> bool {
    let Some(encoding) = encoding else {
        return true;
    };
    let normalized = encoding.trim().to_ascii_lowercase().replace('_', "-");
    if matches!(normalized.as_str(), "utf-8" | "utf8" | "ascii" | "us-ascii") {
        return true;
    }
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeEncodingUnsupported,
        format!("{directive}: :encoding: '{encoding}' is unsupported; files are read as UTF-8"),
        span,
    ));
    false
}

#[cfg(test)]
mod encoding_tests;
#[cfg(test)]
mod line_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod text_bounds_tests;
