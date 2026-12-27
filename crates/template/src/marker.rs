//! How a rendered line is traced back to the line somebody wrote.
//!
//! `MiniJinja` has no source map, and a Jinja pass moves lines around freely:
//! an `{% include %}` splices a whole file in, so every position below it
//! shifts by however long that file is. Without an answer, every diagnostic
//! raised after the first include in a document would name a line that has
//! nothing on it.
//!
//! The answer is to make the text carry it. Before rendering, a marker naming
//! `(template, line)` is injected at the start of every line that does not
//! begin inside a tag; rendering moves those markers around exactly as it
//! moves the text they precede; afterwards they are read off and stripped.
//! What survives is one [`SourceLine`] per rendered line.
//!
//! A marker also names a *column*, and one is injected wherever output text
//! resumes after a tag mid-line, not only at the line's start: a `{{ }}` is
//! rarely as long as the value it renders, and without the marker after it
//! every column to its right would be off by the difference.
//!
//! Three details decide how well it works:
//!
//! - **The last marker on a line wins.** An `{% include %}` written on its own
//!   line renders as that line's marker immediately followed by the included
//!   file's first line and *its* marker. The text visible on that rendered
//!   line is the included file's, so that is what it is attributed to.
//! - **A line with no marker inherits the one above it**, unchanged rather
//!   than incremented. Such a line was produced by a construct spanning
//!   several lines, and the construct is the thing worth pointing at.
//! - **Only the winning line's markers map columns.** A rendered line mixing
//!   text from two written lines is attributed to one of them, and measuring
//!   part of it by the other's columns would name a column of a line the span
//!   does not say it is in.

use crate::scan::Scan;

/// Where one rendered line came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    /// The index into [`RenderedSource::templates`] of the file this line was
    /// written in, or `None` for the document itself.
    ///
    /// [`RenderedSource::templates`]: crate::RenderedSource::templates
    pub template: Option<usize>,
    /// The 1-based line within that file.
    pub line: u32,
    /// Where on that line each column of the rendered line was written.
    pub columns: ColumnMap,
}

impl SourceLine {
    /// The line `line` of `template`, its columns where they were written.
    pub(crate) const fn unshifted(template: Option<usize>, line: u32) -> Self {
        Self {
            template,
            line,
            columns: ColumnMap::IDENTITY,
        }
    }
}

/// Where the columns of one rendered line were written on the line it is
/// attributed to.
///
/// A list of anchors, each pinning a rendered column to the written column the
/// text there came from: the start of the line, and every point where output
/// text resumes after a tag. Between two anchors the text runs as written, so
/// a column is its anchor's plus the distance from it. A `{{ }}` whose value
/// differs in length from the expression is what the anchor after it corrects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMap {
    /// `(rendered, written)` 0-based column pairs, in rendered order; of two
    /// at the same rendered column, the later one is the one that holds.
    anchors: Vec<(u32, u32)>,
}

impl ColumnMap {
    /// The map of a line no tag touched: every column where it was written.
    pub const IDENTITY: Self = Self {
        anchors: Vec::new(),
    };

    /// The 0-based column of the written line the 0-based `rendered` column
    /// of the rendered line came from.
    ///
    /// A column before the first anchor is taken as written: such text was
    /// produced by a construct further left, and its own position is the best
    /// answer there is.
    #[must_use]
    pub fn written_column(&self, rendered: u32) -> u32 {
        // Searched by halves, for a long line of many tags asks once per
        // construct.
        let behind = self
            .anchors
            .partition_point(|(anchor, _)| *anchor <= rendered);
        behind.checked_sub(1).map_or(rendered, |index| {
            let (anchor, written) = self.anchors[index];
            written.saturating_add(rendered - anchor)
        })
    }
}

/// Opens a marker. A C0 control character, because it cannot occur in the
/// reStructuredText being rendered and needs no escaping in a Jinja template.
const MARKER_START: char = '\u{1}';

/// Closes a marker.
const MARKER_END: char = '\u{2}';

/// Returns `text` with a `(source, line, column)` marker at the start of every
/// line that may carry one and at every point where its text resumes after a
/// tag, both per `scan`.
///
/// `source` is 0 for the document and `index + 1` for a template, so the two
/// share one numbering and a marker never has to say which kind it names.
pub(crate) fn inject(text: &str, source: usize, scan: &Scan) -> String {
    let mut marked = String::with_capacity(text.len());
    for (index, line) in text.lines().enumerate() {
        if index > 0 {
            marked.push('\n');
        }
        let number = index + 1;
        if !scan
            .line_starts_inside_tag
            .get(index)
            .copied()
            .unwrap_or(false)
        {
            push_marker(&mut marked, source, number, 0);
        }
        let resumes = scan.text_resumes.get(index).map_or(&[][..], Vec::as_slice);
        let mut pending = resumes.iter().peekable();
        for (column, character) in line.chars().enumerate() {
            while pending.next_if(|resume| **resume == column).is_some() {
                push_marker(&mut marked, source, number, column);
            }
            marked.push(character);
        }
    }
    if text.ends_with('\n') {
        marked.push('\n');
    }
    marked
}

/// Appends the marker naming `column` of `line` in `source`.
fn push_marker(marked: &mut String, source: usize, line: usize, column: usize) {
    marked.push(MARKER_START);
    marked.push_str(&source.to_string());
    marked.push(':');
    marked.push_str(&line.to_string());
    marked.push(':');
    marked.push_str(&column.to_string());
    marked.push(MARKER_END);
}

/// One marker as read back off the rendered text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Marker {
    /// The 0-based character column of the clean rendered line it stood at.
    rendered: u32,
    template: Option<usize>,
    line: u32,
    /// The 0-based column of the written line it names.
    written: u32,
}

/// Strips every marker from `rendered`, returning the clean text and where
/// each of its lines came from.
pub(crate) fn strip(rendered: &str) -> (String, Vec<SourceLine>) {
    let mut text = String::with_capacity(rendered.len());
    let mut lines = Vec::new();
    let mut previous = SourceLine::unshifted(None, 1);
    for (index, line) in rendered.lines().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        let (clean, markers) = read_line(line);
        let source = attribute(&markers)
            .unwrap_or_else(|| SourceLine::unshifted(previous.template, previous.line));
        lines.push(source.clone());
        previous = source;
        text.push_str(&clean);
    }
    if rendered.ends_with('\n') {
        text.push('\n');
    }
    (text, lines)
}

/// Where a rendered line carrying `markers` was written, if it carries any.
///
/// The last marker names the line; its columns are mapped by the markers
/// naming that same line only, so one rendered line is never measured in two
/// files.
fn attribute(markers: &[Marker]) -> Option<SourceLine> {
    let last = markers.last()?;
    let anchors = markers
        .iter()
        .filter(|marker| marker.template == last.template && marker.line == last.line)
        .map(|marker| (marker.rendered, marker.written))
        .collect();
    Some(SourceLine {
        template: last.template,
        line: last.line,
        columns: ColumnMap { anchors },
    })
}

/// One line without its markers, and every marker it carried, in order.
fn read_line(line: &str) -> (String, Vec<Marker>) {
    if !line.contains(MARKER_START) {
        return (line.to_string(), Vec::new());
    }
    let mut clean = String::with_capacity(line.len());
    let mut markers = Vec::new();
    let mut rendered: u32 = 0;
    let mut rest = line;
    while let Some(start) = rest.find(MARKER_START) {
        clean.push_str(&rest[..start]);
        rendered = rendered
            .saturating_add(u32::try_from(rest[..start].chars().count()).unwrap_or(u32::MAX));
        let after = &rest[start + MARKER_START.len_utf8()..];
        let Some(end) = after.find(MARKER_END) else {
            // An unterminated marker is text the document wrote itself.
            clean.push_str(&rest[start..]);
            return (clean, markers);
        };
        if let Some(marker) = parse_marker(&after[..end], rendered) {
            markers.push(marker);
        }
        rest = &after[end + MARKER_END.len_utf8()..];
    }
    clean.push_str(rest);
    (clean, markers)
}

/// Reads a marker's `source:line:column` payload, found at the `rendered`
/// column of the clean line.
fn parse_marker(payload: &str, rendered: u32) -> Option<Marker> {
    let mut fields = payload.split(':');
    let source: usize = fields.next()?.parse().ok()?;
    // Lines count from 1, which text spelling a marker itself may not.
    let line = fields.next()?.parse().ok().filter(|&line| line > 0)?;
    let written = fields.next()?.parse().ok()?;
    if fields.next().is_some() {
        return None;
    }
    Some(Marker {
        rendered,
        template: source.checked_sub(1),
        line,
        written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scan of a template whose lines all start outside a tag, with text
    /// resuming at `resumes` on each.
    fn scanned(resumes: &[&[usize]]) -> Scan {
        Scan {
            line_starts_inside_tag: vec![false; resumes.len()],
            text_resumes: resumes.iter().map(|line| line.to_vec()).collect(),
            includes: Vec::new(),
        }
    }

    /// A column map over `(rendered, written)` anchors.
    fn columns(anchors: &[(u32, u32)]) -> ColumnMap {
        ColumnMap {
            anchors: anchors.to_vec(),
        }
    }

    #[test]
    fn test_inject_marks_every_line_it_may() {
        // Given
        let text = "one\ntwo\n";

        // When
        let marked = inject(text, 0, &scanned(&[&[], &[]]));

        // Then
        assert_eq!(marked, "\u{1}0:1:0\u{2}one\n\u{1}0:2:0\u{2}two\n");
    }

    #[test]
    fn test_inject_skips_a_line_that_begins_inside_a_tag() {
        // Given
        let text = "{% if a\n   or b %}\nyes";
        let mut scan = scanned(&[&[], &[], &[]]);
        scan.line_starts_inside_tag[1] = true;

        // When
        let marked = inject(text, 2, &scan);

        // Then
        assert_eq!(
            marked,
            "\u{1}2:1:0\u{2}{% if a\n   or b %}\n\u{1}2:3:0\u{2}yes"
        );
    }

    #[test]
    fn test_inject_marks_where_text_resumes_after_a_tag() {
        // Given
        let text = "{{ a }} see";

        // When
        let marked = inject(text, 0, &scanned(&[&[7]]));

        // Then
        assert_eq!(marked, "\u{1}0:1:0\u{2}{{ a }}\u{1}0:1:7\u{2} see");
    }

    #[test]
    fn test_inject_keeps_a_missing_trailing_newline_missing() {
        // Given
        let text = "one";

        // When
        let marked = inject(text, 0, &scanned(&[&[]]));

        // Then
        assert_eq!(marked, "\u{1}0:1:0\u{2}one");
    }

    #[test]
    fn test_strip_removes_the_markers_and_reports_their_origin() {
        // Given
        let rendered = "\u{1}0:1:0\u{2}one\n\u{1}1:4:0\u{2}two\n";

        // When
        let (text, lines) = strip(rendered);

        // Then
        assert_eq!(text, "one\ntwo\n");
        assert_eq!(
            lines,
            vec![
                SourceLine {
                    template: None,
                    line: 1,
                    columns: columns(&[(0, 0)]),
                },
                SourceLine {
                    template: Some(0),
                    line: 4,
                    columns: columns(&[(0, 0)]),
                },
            ]
        );
    }

    #[test]
    fn test_strip_maps_the_columns_after_a_substitution_to_where_they_were_written() {
        // Given: what `{{ a }} see` renders as when `a` is `x`.
        let rendered = "\u{1}0:1:0\u{2}x\u{1}0:1:7\u{2} see";

        // When
        let (text, lines) = strip(rendered);

        // Then
        assert_eq!(text, "x see");
        assert_eq!(lines[0].columns, columns(&[(0, 0), (1, 7)]));
    }

    #[test]
    fn test_strip_lets_the_last_marker_on_a_line_win() {
        // Given: what an `{% include %}` on its own line renders as.
        let rendered = "\u{1}0:2:0\u{2}\u{1}1:1:0\u{2}header";

        // When
        let (text, lines) = strip(rendered);

        // Then
        assert_eq!(text, "header");
        assert_eq!(
            lines,
            vec![SourceLine {
                template: Some(0),
                line: 1,
                columns: columns(&[(0, 0)]),
            }]
        );
    }

    #[test]
    fn test_strip_maps_columns_by_the_winning_lines_markers_only() {
        // Given: an include mid-line whose text ends without a newline
        let rendered = "\u{1}0:1:0\u{2}Intro \u{1}1:1:0\u{2}foo\u{1}0:1:27\u{2} tail";

        // When
        let (_, lines) = strip(rendered);

        // Then the header's marker does not measure the document's line
        assert_eq!(lines[0].template, None);
        assert_eq!(lines[0].columns, columns(&[(0, 0), (9, 27)]));
    }

    #[test]
    fn test_strip_lets_an_unmarked_line_inherit_the_one_above() {
        // Given
        let rendered = "\u{1}0:7:0\u{2}{{ a }}\u{1}0:7:7\u{2}one\ntwo";

        // When
        let (_, lines) = strip(rendered);

        // Then the line is inherited, but not the columns of the one above
        assert_eq!((lines[1].template, lines[1].line), (None, 7));
        assert_eq!(lines[1].columns, ColumnMap::IDENTITY);
    }

    #[test]
    fn test_strip_leaves_text_that_only_looks_like_a_marker() {
        // Given: a start byte with nothing closing it.
        let rendered = "a\u{1}0:1 b";

        // When
        let (text, lines) = strip(rendered);

        // Then
        assert_eq!(text, "a\u{1}0:1 b");
        assert_eq!(lines, vec![SourceLine::unshifted(None, 1)]);
    }

    #[test]
    fn test_attribute_has_nothing_to_say_without_markers() {
        // Given / When / Then
        assert_eq!(attribute(&[]), None);
    }

    #[test]
    fn test_parse_marker_reads_a_payload_and_refuses_nonsense() {
        // Given / When / Then
        assert_eq!(
            parse_marker("0:12:3", 5),
            Some(Marker {
                rendered: 5,
                template: None,
                line: 12,
                written: 3,
            })
        );
        assert_eq!(
            parse_marker("3:1:0", 0).map(|marker| marker.template),
            Some(Some(2))
        );
        assert_eq!(parse_marker("nope", 0), None);
        assert_eq!(parse_marker("0:1", 0), None);
        assert_eq!(parse_marker("0:x:1", 0), None);
        assert_eq!(parse_marker("0:1:2:3", 0), None);
    }

    #[test]
    fn test_read_line_returns_the_line_untouched_when_it_holds_no_marker() {
        // Given
        let line = "plain text";

        // When
        let (clean, markers) = read_line(line);

        // Then
        assert_eq!(clean, "plain text");
        assert_eq!(markers, Vec::new());
    }

    #[test]
    fn test_read_line_counts_a_markers_column_in_characters() {
        // Given
        let line = "π\u{1}0:1:9\u{2}x";

        // When
        let (clean, markers) = read_line(line);

        // Then
        assert_eq!(clean, "πx");
        assert_eq!(markers[0].rendered, 1);
    }

    #[test]
    fn test_written_column_adds_the_distance_from_the_anchor_before_it() {
        // Given: `{{ a }} see` rendered as `x see`
        let map = columns(&[(0, 0), (1, 7)]);

        // When / Then
        assert_eq!(map.written_column(0), 0, "the value sits where `{{` was");
        assert_eq!(map.written_column(1), 7);
        assert_eq!(map.written_column(3), 9);
    }

    #[test]
    fn test_written_column_is_found_as_fast_before_many_tags() {
        // Given — a line with tags, and one with 64 times as many
        let lines =
            [100, 6400].map(|tags| columns(&(0..tags).map(|tag| (tag, tag)).collect::<Vec<_>>()));
        let mut shortest = [std::time::Duration::MAX; 2];

        // When — many lookups at the start of each, in turn, so that a load on the
        // machine meets both. There are more rounds while a load may be to blame.
        for round in 0..50 {
            if round >= 3 && shortest[1] < shortest[0] * 16 {
                break;
            }
            for (line, shortest) in lines.iter().zip(&mut shortest) {
                let start = std::time::Instant::now();
                for _ in 0..500 {
                    std::hint::black_box(line.written_column(0));
                }
                *shortest = start.elapsed().min(*shortest);
            }
        }

        // Then — searching by halves takes about twice as long, and going through
        // all of them 64 times
        let [few, many] = shortest;
        assert!(many < few * 16, "{few:?} and {many:?}");
    }

    #[test]
    fn test_written_column_lets_the_later_of_two_anchors_at_one_column_hold() {
        // Given
        let map = columns(&[(0, 0), (0, 10)]);

        // When / Then
        assert_eq!(map.written_column(2), 12);
    }

    #[test]
    fn test_written_column_keeps_a_column_before_every_anchor() {
        // Given
        let map = columns(&[(4, 20)]);

        // When / Then
        assert_eq!(map.written_column(2), 2);
        assert_eq!(ColumnMap::IDENTITY.written_column(5), 5);
    }

    #[test]
    fn test_written_column_of_a_marker_the_text_spells_itself_does_not_overflow() {
        // Given — a document may hold the very characters a marker is made of
        let (_, lines) = strip("\u{1}0:1:4294967295\u{2}abc");

        // When / Then
        assert_eq!(lines[0].columns.written_column(2), u32::MAX);
    }

    #[test]
    fn test_parse_marker_refuses_a_line_before_the_first() {
        // When / Then
        assert_eq!(parse_marker("0:0:0", 0), None);
        assert!(parse_marker("0:1:0", 0).is_some());
    }
}
