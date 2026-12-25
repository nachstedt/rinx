//! Tables, as in GitHub's Markdown.

use super::rule::Interrupted;
use super::state::State;
use crate::characters::is_space;
use crate::text::{Slice, Text};
use crate::tree::{Alignment, BlockKind, Table, TableRow};

/// How many cells may be missing from a table's rows before it ends. A short
/// text could otherwise make a very large page.
const MOST_MISSING_CELLS: usize = 0x10000;

/// The first two lines of a table.
struct Header<'a> {
    alignments: Vec<Option<Alignment>>,
    cells: Vec<Text<'a>>,
}

/// Whether a table starts on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    header(state, line, state.line_end).is_some()
}

/// Reads the table at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    let Header { alignments, cells } = header(state, start, end)?;
    let columns = alignments.len();
    let mut rows = Vec::new();
    let mut line = start + 2;
    // Surplus cells make up for missing ones.
    let (mut missing, mut surplus) = (0, 0);
    while line < end && !is_end(state, line) {
        let mut cells = cells_on(state, line);
        missing += columns.saturating_sub(cells.len());
        surplus += cells.len().saturating_sub(columns);
        if missing > surplus + MOST_MISSING_CELLS {
            break;
        }
        let surplus = cells.split_off(columns.min(cells.len()));
        rows.push(TableRow {
            line,
            cells,
            surplus,
        });
        line += 1;
    }
    state.line = line;
    let head = TableRow {
        line: start,
        cells,
        surplus: Vec::new(),
    };
    Some(BlockKind::Table(Table {
        alignments,
        head,
        rows,
    }))
}

/// Whether the rows of a table end above `line`.
fn is_end(state: &State, line: usize) -> bool {
    state.is_outdented(line)
        || state.is_code(line)
        || row_on(state, line).text.is_empty()
        || state.ends(Interrupted::Table, line)
}

/// The header on `line` and the one below, if both are before `end` and have
/// as many cells.
fn header<'a>(state: &State<'a>, line: usize, end: usize) -> Option<Header<'a>> {
    let below = line + 1;
    // Most lines are ruled out by the first character of the one below.
    let is_likely = below < end && matches!(state.first_byte(below), Some(b'|' | b'-' | b':'));
    if !is_likely || state.is_outdented(below) || state.is_code(below) || state.is_code(line) {
        return None;
    }
    let alignments = alignments(state.content(below))?;
    if !row_on(state, line).text.contains('|') {
        return None;
    }
    let cells = cells_on(state, line);
    (!cells.is_empty() && cells.len() == alignments.len()).then_some(Header { alignments, cells })
}

/// The alignment of each column by the line below the header, `written`, which
/// is made of `-`, `:`, `|` and spaces.
fn alignments(written: &str) -> Option<Vec<Option<Alignment>>> {
    let bytes = written.as_bytes();
    let is_allowed = |&byte: &u8| matches!(byte, b'|' | b'-' | b':') || is_space(byte);
    // `- ` starts a list.
    let is_item = bytes.first() == Some(&b'-') && bytes.get(1).copied().is_some_and(is_space);
    if bytes.len() < 2 || is_item || !bytes.iter().all(is_allowed) {
        return None;
    }
    let mut columns: Vec<_> = written
        .split('|')
        .map(|column| column.trim_matches([' ', '\t']))
        .collect();
    // Before the first `|` and after the last nothing needs to stand.
    if columns.last().is_some_and(|column| column.is_empty()) {
        columns.pop();
    }
    if columns.first().is_some_and(|column| column.is_empty()) {
        columns.remove(0);
    }
    let are_columns = columns.iter().all(|column| is_column(column));
    are_columns.then(|| columns.into_iter().map(alignment).collect())
}

/// Whether `column` stands for one: dashes with a `:` at either end, at both or
/// at none.
fn is_column(column: &str) -> bool {
    let after = column.strip_prefix(':').unwrap_or(column);
    let dashes = after.strip_suffix(':').unwrap_or(after);
    !dashes.is_empty() && dashes.bytes().all(|byte| byte == b'-')
}

/// The alignment that `column`, which [is one](is_column), stands for.
fn alignment(column: &str) -> Option<Alignment> {
    match (column.starts_with(':'), column.ends_with(':')) {
        (true, true) => Some(Alignment::Center),
        (true, false) => Some(Alignment::Left),
        (false, true) => Some(Alignment::Right),
        (false, false) => None,
    }
}

/// What stands on `line`, without the whitespace around it.
fn row_on<'a>(state: &State<'a>, line: usize) -> Slice<'a> {
    let marks = state.marks(line);
    state
        .slice(line, marks.content, marks.end)
        .trimmed_unicode_start()
        .trimmed_unicode_end()
}

/// The cells of the row on `line`.
fn cells_on<'a>(state: &State<'a>, line: usize) -> Vec<Text<'a>> {
    let mut cells = split_cells(row_on(state, line));
    // The `|` at either end of a row belongs to no cell.
    let is_nothing = |cell: &Vec<Slice>| cell.iter().all(|piece| piece.text.is_empty());
    if cells.first().is_some_and(is_nothing) {
        cells.remove(0);
    }
    if cells.last().is_some_and(is_nothing) {
        cells.pop();
    }
    cells.into_iter().map(cell_text).collect()
}

/// What stands between the `|` of `row` (`escapedSplit`). A cell is taken apart
/// at each `\|` in it, without the backslash.
///
/// A backslash escapes a `|` whatever stands before it, even another one.
fn split_cells(row: Slice) -> Vec<Vec<Slice>> {
    let mut cells = Vec::new();
    let mut pieces = Vec::new();
    // What is not in a piece yet, and the byte of the row it starts at.
    let (mut rest, mut from) = (row, 0);
    let mut before = 0;
    for (at, byte) in row.text.bytes().enumerate() {
        if byte == b'|' {
            let is_escaped = before == b'\\';
            let (piece, after) = rest.split_at(at - usize::from(is_escaped) - from);
            pieces.push(piece);
            // Past the `|`, or past the backslash.
            rest = after.split_at(1).1;
            from = if is_escaped { at } else { at + 1 };
            if !is_escaped {
                cells.push(std::mem::take(&mut pieces));
            }
        }
        before = byte;
    }
    pieces.push(rest);
    cells.push(pieces);
    cells
}

/// The text of the cell made of `pieces`, without the whitespace around it.
fn cell_text(mut pieces: Vec<Slice>) -> Text {
    if let Some(first) = pieces.first_mut() {
        *first = first.trimmed_unicode_start();
        // The next piece starts with `|`.
        if first.text.is_empty() && pieces.len() > 1 {
            pieces.remove(0);
        }
    }
    if let Some(last) = pieces.last_mut() {
        *last = last.trimmed_unicode_end();
    }
    Text::new(pieces.into_iter().map(Into::into).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    /// The table `text` starts with.
    fn table(text: &str) -> Option<Table<'_>> {
        let mut state = state(text);
        let end = state.line_end;
        match read(&mut state, 0, end)? {
            BlockKind::Table(table) => Some(table),
            other => panic!("a table: {other:?}"),
        }
    }

    /// The cells of `row` as strings.
    fn joined(cells: &[Text]) -> Vec<String> {
        cells.iter().map(|cell| cell.joined().into()).collect()
    }

    #[test]
    fn test_read_takes_the_rows_below_the_header() {
        // Given
        let text = "| a | *b* |\n|:--|--:|\n| 1 |\nc | d | e |\n\nf";

        // When
        let table = table(text).expect("a table");

        // Then
        assert_eq!(
            table.alignments,
            [Some(Alignment::Left), Some(Alignment::Right)]
        );
        assert_eq!((table.head.line, table.rows.len()), (0, 2));
        assert_eq!(joined(&table.head.cells), ["a", "*b*"]);
        assert_eq!(joined(&table.rows[0].cells), ["1"]);
        assert_eq!(joined(&table.rows[1].cells), ["c", "d"]);
        assert_eq!(joined(&table.rows[1].surplus), ["e"]);
        assert_eq!(table.rows[1].line, 3);
    }

    #[test]
    fn test_read_ends_where_a_quote_would() {
        // Given
        let header = "a|b\n-|-\n";
        let ending = [
            "", "# x", "- x", "> x", "    x", "***", "<div>", "% x", "(x)=",
        ];
        let continuing = ["x", "2 x", "[^x]: y", "[x]: y", "=", "<a>"];

        for (lines, ends) in [(&ending[..], true), (&continuing[..], false)] {
            for line in lines {
                // When
                let text = format!("{header}{line}\n");
                let table = table(&text).expect("a table");

                // Then
                assert_eq!(table.rows.is_empty(), ends, "{line}");
            }
        }
    }

    #[test]
    fn test_read_ends_with_the_block_around_it() {
        // Given
        let text = "- x\n  a|b\n  -|-\n  c|d\ne|f";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-4",
                " item 0-4",
                "  paragraph 0-1 \"x\"",
                "  table 1-4 [\"a\", \"b\"] [\"c\", \"d\"]",
                "paragraph 4-5 \"e|f\"",
            ]
        );
    }

    #[test]
    fn test_read_ends_when_too_many_cells_are_missing() {
        // Given — 256 cells are missing in the first row, 255 in the others
        let text = format!(
            "{}\n{}\n|\n{}",
            "|a".repeat(256),
            "|-".repeat(256),
            "x|\n".repeat(300)
        );

        // When
        let table = table(&text).expect("a table");

        // Then
        assert_eq!(table.rows.len(), 1 + (0x10000 - 256) / 255);
        assert_eq!(table.rows[0].cells, []);
    }

    #[test]
    fn test_read_lets_surplus_cells_make_up_for_missing_ones() {
        // Given — 5 cells too many in each of the first rows, 3 too few below
        let rows = "a|b|c|d|e|f|g|h\n".repeat(20_000) + &"|\n".repeat(40_000);
        let text = "a|b|c\n-|-|-\n".to_string() + &rows;

        // When
        let table = table(&text).expect("a table");

        // Then
        assert_eq!(table.rows.len(), 60_000);
    }

    #[test]
    fn test_header_needs_two_lines_with_as_many_cells() {
        // Given
        let cases = [
            ("a|b\n-|-", true),
            ("|a|\n|-|", true),
            ("a|\n-|", true),
            ("a\\|b|c\n-|-", true),
            ("a\n|-|", false),
            ("a|b\n-|-|-", false),
            ("|\n|-|", false),
            ("|\n| ", false),
            ("a|b", false),
            ("a|b\n    -|-", false),
            ("    a|b\n-|-", false),
            ("a|b\n\n-|-", false),
        ];

        for (text, expected) in cases {
            // When
            let state = state(text);
            let found = header(&state, 0, state.line_end);

            // Then
            assert_eq!(found.is_some(), expected, "{text}");
            assert_eq!(starts(&state, 0), expected, "{text}");
        }
    }

    #[test]
    fn test_header_is_not_completed_by_a_line_outside_the_block() {
        // Given
        let text = "> x\n> a|b\n|-|-\n";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline, ["quote 0-3", " paragraph 0-3 \"x\\na|b\\n|-|-\""]);
    }

    #[test]
    fn test_header_does_not_look_past_the_end() {
        // Given
        let state = state("a|b\n-|-");

        // When / Then
        assert!(header(&state, 0, 1).is_none());
    }

    #[test]
    fn test_is_end_for_a_line_of_unicode_spaces() {
        // Given
        let state = state("a|b\n-|-\n\u{3000}\nc");

        // When / Then
        assert!(is_end(&state, 2));
        assert!(!is_end(&state, 3));
    }

    #[test]
    fn test_alignments_allow_nothing_at_the_ends_only() {
        // Given
        let [left, center, right] = [Alignment::Left, Alignment::Center, Alignment::Right];
        let cases = [
            (
                "|:-|:-:|-:|",
                Some(vec![Some(left), Some(center), Some(right)]),
            ),
            (" - | --\t", Some(vec![None, None])),
            ("|", None),
            ("||", None),
            ("-", None),
            ("- |-", None),
            ("-||-", None),
            ("-|- -", None),
            ("-|a", None),
            ("-|:", None),
            ("-|::-", None),
        ];

        for (written, expected) in cases {
            // When / Then
            assert_eq!(alignments(written), expected, "{written}");
        }
    }

    #[test]
    fn test_is_column_takes_dashes_with_colons_at_the_ends() {
        // Given / When / Then
        assert!(["-", "---", ":-", "-:", ":-:"].into_iter().all(is_column));
        assert!(!["", ":", "::", "-:-", "- -"].into_iter().any(is_column));
    }

    #[test]
    fn test_alignment_depends_on_the_colons() {
        // Given / When / Then
        assert_eq!(alignment("---"), None);
        assert_eq!(alignment(":-"), Some(Alignment::Left));
        assert_eq!(alignment(":-:"), Some(Alignment::Center));
        assert_eq!(alignment("-:"), Some(Alignment::Right));
    }

    #[test]
    fn test_row_on_trims_unicode_spaces() {
        // Given
        let state = state("  \u{a0}é| \u{3000}");

        // When / Then
        assert_eq!(row_on(&state, 0), slice(0, 3, "é|"));
    }

    #[test]
    fn test_cells_on_drops_the_lines_at_the_ends() {
        // Given
        let cases = [
            ("|a|b|", vec!["a", "b"]),
            ("a|b", vec!["a", "b"]),
            ("||", vec![""]),
            ("|", vec![]),
            ("| |a", vec!["", "a"]),
            ("a|\\|", vec!["a", "|"]),
            ("\\", vec!["\\"]),
        ];

        for (line, expected) in cases {
            // When
            let cells = cells_on(&state(line), 0);

            // Then
            assert_eq!(joined(&cells), expected, "{line}");
        }
    }

    #[test]
    fn test_split_cells_knows_where_each_piece_stands() {
        // Given
        let row = slice(3, 2, "é\\|b|\\\\|c");

        // When
        let cells = split_cells(row);

        // Then
        let first = vec![slice(3, 2, "é"), slice(3, 4, "|b")];
        let second = vec![slice(3, 7, "\\"), slice(3, 9, "|c")];
        assert_eq!(cells, [first, second]);
    }

    #[test]
    fn test_cell_text_trims_the_whole_and_leaves_out_nothing_else() {
        // Given
        let pieces = vec![
            slice(0, 1, " \u{a0}"),
            slice(0, 4, "|a "),
            slice(0, 8, "| "),
        ];

        // When
        let text = cell_text(pieces);

        // Then
        assert_eq!(text.joined(), "|a |");
        assert_eq!(text.lines()[0], slice(0, 4, "|a ").into());
        assert_eq!(cell_text(vec![slice(0, 1, "  ")]).lines().len(), 1);
    }
}
