//! The part of a file `.. include::` splices in: docutils' `:start-line:`,
//! `:end-line:`, `:start-after:` and `:end-before:`.
//!
//! docutils narrows the text to the lines first and then searches the markers
//! in what is left. A marker is any run of characters, not a line: what stands
//! beside it on its line is kept, so `:start-after: BEGIN` leaves the rest of
//! the line `BEGIN` is on, and `:end-before: END` leaves the `.. ` of a
//! `.. END` — which reads as an empty comment.

use std::ops::Range;

use rinx_ast::{Diagnostic, DiagnosticCode, Span};

use super::report::{report_empty_selection, report_missing_marker};
use crate::diagnostics::Diagnostics;

/// The clipping options of an `.. include::`, as written.
///
/// Nothing is validated until [`Self::apply`], the only place the file's
/// contents are known and so the only one where a line past its end can be
/// detected. Two of them are the same clip only when they are written alike,
/// which is what tells an include that repeats from one that takes another
/// part of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Clip {
    /// `:start-line:` — a **0-based** index, negative counting from the end;
    /// the line at it is included.
    pub start_line: Option<i32>,
    /// `:end-line:` — an index like `start_line`; the line at it is *excluded*.
    pub end_line: Option<i32>,
    /// `:start-after:` — begin right after this text.
    pub start_after: Option<String>,
    /// `:end-before:` — end right before this text.
    pub end_before: Option<String>,
}

/// The text a [`Clip`] left of a file, and where in the file it starts.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::directives) struct ClippedText<'t> {
    /// The text that is left.
    pub text: &'t str,
    /// How many lines of the file end above the text.
    pub lines_above: usize,
    /// How many characters of the text's first line stand before it.
    pub characters_before: usize,
}

impl<'t> ClippedText<'t> {
    /// The part of `file` between two byte offsets.
    fn at(file: &'t str, range: Range<usize>) -> Self {
        let above = &file[..range.start];
        let line_start = above.rfind('\n').map_or(0, |newline| newline + 1);
        Self {
            text: &file[range],
            lines_above: above.matches('\n').count(),
            characters_before: above[line_start..].chars().count(),
        }
    }
}

impl Clip {
    /// Whether no clipping option was written at all.
    const fn is_empty(&self) -> bool {
        self.start_line.is_none()
            && self.end_line.is_none()
            && self.start_after.is_none()
            && self.end_before.is_none()
    }

    /// Clips `file`, reporting whatever left nothing of it.
    ///
    /// Returns `None` when nothing is left, having pushed a diagnostic; the
    /// caller degrades the directive. `span` is the directive's own, since the
    /// file's lines have no position in the document being parsed. A file that
    /// is not clipped is returned whole, even if it is empty.
    pub(in crate::directives) fn apply<'t>(
        &self,
        file: &'t str,
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<ClippedText<'t>> {
        if self.is_empty() {
            return Some(ClippedText::at(file, 0..file.len()));
        }
        let Range { mut start, mut end } = self.line_bounds(file, directive, diagnostics, span)?;
        if let Some(marker) = &self.start_after {
            let Some(found) = file[start..end].find(marker) else {
                report_missing_marker(file, marker, ":start-after:", directive, diagnostics, span);
                return None;
            };
            start += found + marker.len();
        }
        if let Some(marker) = self.end_before.as_ref().filter(|marker| !marker.is_empty()) {
            let Some(found) = file[start..end].find(marker) else {
                report_missing_marker(file, marker, ":end-before:", directive, diagnostics, span);
                return None;
            };
            end = start + found;
        }
        // Between a `.. BEGIN` and the `.. END` right below it, the `..` of
        // the latter is all there is, and it shows nothing either.
        if matches!(file[start..end].trim(), "" | "..") {
            report_empty_selection(file.lines().count(), directive, diagnostics, span);
            return None;
        }
        Some(ClippedText::at(file, start..end))
    }

    /// The byte offsets of the lines `:start-line:` and `:end-line:` select,
    /// without the last one's line ending.
    fn line_bounds(
        &self,
        file: &str,
        directive: &str,
        diagnostics: &mut Diagnostics,
        span: Option<Span>,
    ) -> Option<Range<usize>> {
        if self.start_line.is_none() && self.end_line.is_none() {
            return Some(0..file.len());
        }
        let total = file.lines().count();
        let start = self.start_line.map_or(0, |index| line_index(index, total));
        let end = self
            .end_line
            .map_or(total, |index| line_index(index, total));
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
                format!(
                    "{directive}: :end-line: {} is before :start-line: {}",
                    self.end_line.unwrap_or_default(),
                    self.start_line.unwrap_or_default()
                ),
                span,
            ));
            return None;
        }
        let start = line_offset(file, start);
        let end = line_offset(file, end);
        let selected = &file[start..end];
        Some(start..start + selected.strip_suffix('\n').unwrap_or(selected).len())
    }
}

/// The index of the line `written` names in a file of `total` lines: as a
/// Python slice's bound, a negative one counts from the end and stops at the
/// first line.
fn line_index(written: i32, total: usize) -> usize {
    let distance = usize::try_from(written.unsigned_abs()).unwrap_or(usize::MAX);
    if written < 0 {
        total.saturating_sub(distance)
    } else {
        distance
    }
}

/// The byte offset the line at the 0-based `index` starts at, which is the end
/// of `text` for one past its last line.
fn line_offset(text: &str, index: usize) -> usize {
    text.split_inclusive('\n').take(index).map(str::len).sum()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{FILE, a_span, codes};
    use super::*;

    /// Applies `clip` to `file` as an `.. include::` does.
    fn apply<'t>(clip: &Clip, file: &'t str) -> (Option<ClippedText<'t>>, Diagnostics) {
        let mut diagnostics = Diagnostics::default();
        let clipped = clip.apply(file, "include", &mut diagnostics, Some(a_span()));
        (clipped, diagnostics)
    }

    /// The text `clip` leaves of `file`, which must be reported nowhere.
    fn text<'t>(clip: &Clip, file: &'t str) -> &'t str {
        let (clipped, diagnostics) = apply(clip, file);
        assert_eq!(codes(&diagnostics), vec![]);
        clipped.expect("something is left").text
    }

    /// The codes reported for a `clip` that leaves nothing of `file`.
    fn refusal(clip: &Clip, file: &str) -> Vec<DiagnosticCode> {
        let (clipped, diagnostics) = apply(clip, file);
        assert_eq!(clipped, None);
        codes(&diagnostics)
    }

    fn line_clip(start: Option<i32>, end: Option<i32>) -> Clip {
        Clip {
            start_line: start,
            end_line: end,
            ..Clip::default()
        }
    }

    fn marker_clip(start: &str, end: &str) -> Clip {
        Clip {
            start_after: (!start.is_empty()).then(|| start.to_string()),
            end_before: (!end.is_empty()).then(|| end.to_string()),
            ..Clip::default()
        }
    }

    #[test]
    fn test_no_options_leave_the_whole_file() {
        // Given / When / Then
        assert!(Clip::default().is_empty());
        assert_eq!(text(&Clip::default(), "one\n"), "one\n");
        assert_eq!(text(&Clip::default(), ""), "");
    }

    #[test]
    fn test_any_option_makes_a_clip_not_empty() {
        // Given / When / Then
        assert!(!line_clip(Some(1), None).is_empty());
        assert!(!line_clip(None, Some(1)).is_empty());
        assert!(!marker_clip("a", "").is_empty());
        assert!(!marker_clip("", "a").is_empty());
    }

    #[test]
    fn test_line_indices_are_zero_based_and_end_exclusive() {
        // Given / When
        let (clipped, _) = apply(&line_clip(Some(1), Some(3)), FILE);

        // Then
        assert_eq!(
            clipped,
            Some(ClippedText {
                text: "two\nthree",
                lines_above: 1,
                characters_before: 0,
            })
        );
    }

    #[test]
    fn test_negative_line_indices_count_from_the_end() {
        // Given / When / Then
        assert_eq!(text(&line_clip(Some(-2), None), FILE), "four\nfive");
        assert_eq!(text(&line_clip(None, Some(-3)), FILE), "one\ntwo");
        assert_eq!(text(&line_clip(Some(-9), Some(1)), FILE), "one");
    }

    #[test]
    fn test_an_end_line_past_the_file_is_clamped_rather_than_reported() {
        // Given / When / Then
        assert_eq!(text(&line_clip(Some(3), Some(99)), FILE), "four\nfive");
    }

    #[test]
    fn test_impossible_line_indices_are_reported() {
        // Given a start past the file, and an end before the start
        for clip in [
            line_clip(Some(99), None),
            line_clip(Some(3), Some(1)),
            line_clip(Some(3), Some(-4)),
        ] {
            // When / Then
            assert_eq!(
                refusal(&clip, FILE),
                vec![DiagnosticCode::IncludeInvalidLineRange]
            );
        }
    }

    #[test]
    fn test_markers_cut_at_their_characters() {
        // Given text on both sides of both markers
        let file = "skip\na BEGIN b\nc END d\n";

        // When
        let (clipped, _) = apply(&marker_clip("BEGIN", "END"), file);

        // Then
        assert_eq!(
            clipped,
            Some(ClippedText {
                text: " b\nc ",
                lines_above: 1,
                characters_before: 7,
            })
        );
    }

    #[test]
    fn test_the_end_marker_is_searched_after_the_start_marker() {
        // Given / When / Then — also on the start marker's own line
        assert_eq!(text(&marker_clip("|", "|"), "a | b | c"), " b ");
        assert_eq!(text(&marker_clip("M", "M"), "M\nx\nM\ny"), "\nx\n");
    }

    #[test]
    fn test_a_marker_may_span_lines() {
        // Given / When / Then
        assert_eq!(text(&marker_clip("two\nthree", ""), FILE), "\nfour\nfive");
    }

    #[test]
    fn test_markers_are_searched_in_the_selected_lines_only() {
        // Given a marker above the first selected line
        let clip = Clip {
            start_line: Some(2),
            start_after: Some("one".to_string()),
            ..Clip::default()
        };

        // When / Then
        assert_eq!(
            refusal(&clip, FILE),
            vec![DiagnosticCode::IncludeTextNotFound]
        );
    }

    #[test]
    fn test_a_marker_that_is_not_found_is_reported() {
        // Given a typo in either marker, and an end above the start
        for clip in [
            marker_clip("nowhere", ""),
            marker_clip("", "nowhere"),
            marker_clip("four", "two"),
        ] {
            // When / Then
            assert_eq!(
                refusal(&clip, FILE),
                vec![DiagnosticCode::IncludeTextNotFound]
            );
        }
    }

    #[test]
    fn test_a_clip_leaving_nothing_to_show_is_reported() {
        // Given a marker at the very end, and two with nothing between them
        for (clip, file) in [
            (marker_clip("five", ""), FILE),
            (marker_clip("BEGIN", "END"), ".. BEGIN\n\n.. END\n"),
        ] {
            // When / Then
            assert_eq!(
                refusal(&clip, file),
                vec![DiagnosticCode::IncludeEmptySelection]
            );
        }
    }

    #[test]
    fn test_line_index_reads_a_python_slice_bound() {
        // Given / When / Then
        assert_eq!(line_index(7, 5), 7);
        assert_eq!(line_index(-1, 5), 4);
        assert_eq!(line_index(i32::MIN, 5), 0);
    }

    #[test]
    fn test_line_offset_finds_where_a_line_starts() {
        // Given / When / Then
        assert_eq!(line_offset("é\nb\n", 0), 0);
        assert_eq!(line_offset("é\nb\n", 1), 3);
        assert_eq!(line_offset("é\nb\n", 9), 5);
    }
}
