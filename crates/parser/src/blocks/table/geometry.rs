use super::cell_borders::CellBorders;

/// Whether `line` opens or closes a grid table, as docutils'
/// `grid_table_top_pat` (`\+-[-+]+-\+ *$`) decides: a `+`/`-` border that
/// starts with `+-` and ends with `-+`. A line of only `+` characters is a
/// section adornment or transition instead.
pub(in crate::blocks) fn is_grid_table_top(line: &str) -> bool {
    is_border_line(line, '-')
}

/// Whether `line` is the separator between a table's header and body, as
/// docutils' `head_body_separator_pat` (`\+=[=+]+=\+ *$`) decides: a border
/// drawn with `=` throughout.
pub(super) fn is_header_separator(line: &str) -> bool {
    is_border_line(line, '=')
}

/// Whether `line` is a border from its first character to its last: `+`
/// corners with `rule` beside the outermost two, and nothing else.
fn is_border_line(line: &str, rule: char) -> bool {
    let inner = line.strip_prefix('+').and_then(|l| l.strip_suffix('+'));
    inner.is_some_and(|inner| {
        inner.len() >= 3
            && inner.starts_with(rule)
            && inner.ends_with(rule)
            && inner.chars().all(|c| c == '+' || c == rule)
    })
}

/// Extracts the text inside a cell's borders.
pub(super) fn extract_cell_text(grid: &[Vec<char>], cell: CellBorders) -> NormalizedCell {
    let cell_lines: Vec<String> = grid[cell.top + 1..cell.bottom]
        .iter()
        .map(|row| row[cell.left + 1..cell.right].iter().collect())
        .collect();

    normalize_cell_lines(cell_lines)
}

/// One table cell's content after normalization, together with where that
/// content starts relative to the rectangle it was sliced from.
///
/// The two offsets exist so a diagnostic raised while parsing the cell's
/// content can still name a real line and column in the `.rst`: normalization
/// deliberately throws away leading blank lines and a shared left margin, and
/// without recording how much it dropped, every position inside a table cell
/// would be wrong by that amount.
#[derive(Debug)]
pub(crate) struct NormalizedCell {
    pub(crate) lines: Vec<String>,
    /// Blank lines dropped from the top of the rectangle.
    pub(crate) first_line_offset: usize,
    /// Characters of shared margin stripped from the left of every line.
    pub(crate) column_offset: usize,
}

/// Normalizes the raw character rectangle sliced out for one table cell:
/// strips the shared leading margin and trailing whitespace per line (RST
/// spec: cell margins "are removed before processing"), and trims leading/
/// trailing blank lines. Shared with [`super::simple_table`], whose cells are
/// delimited by whitespace columns rather than `|` but need the exact same
/// treatment once sliced.
pub(crate) fn normalize_cell_lines(mut cell_lines: Vec<String>) -> NormalizedCell {
    let min_indent = cell_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
        .min()
        .unwrap_or(0);

    for line in &mut cell_lines {
        if line.trim().is_empty() {
            line.clear();
        } else {
            *line = line.chars().skip(min_indent).collect::<String>();
            let trimmed_len = line.trim_end().len();
            line.truncate(trimmed_len);
        }
    }

    let mut first_line_offset = 0;
    while cell_lines.first().is_some_and(String::is_empty) {
        cell_lines.remove(0);
        first_line_offset += 1;
    }
    while cell_lines.last().is_some_and(String::is_empty) {
        cell_lines.pop();
    }

    NormalizedCell {
        lines: cell_lines,
        first_line_offset,
        column_offset: min_indent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- is_border_line ---

    #[test]
    fn test_is_border_line_accepts_only_a_border_of_the_given_rule() {
        // Given a border, then ones with a corner missing at either end, text
        // inside, another rule, and nothing between two corners
        let lines = [
            "+---+---+",
            "----+---+",
            "+---+----",
            "+---+ a +",
            "+===+===+",
            "++",
        ];

        // When
        let accepted = lines.map(|line| is_border_line(line, '-'));

        // Then
        assert_eq!(accepted, [true, false, false, false, false, false]);
    }

    // --- is_grid_table_top ---

    #[test]
    fn test_is_grid_table_top_accepts_dash_borders() {
        // Given
        let tops = ["+---+---+", "+-+-+", "+-----+"];

        // When
        let accepted: Vec<bool> = tops.iter().map(|line| is_grid_table_top(line)).collect();

        // Then
        assert_eq!(accepted, vec![true, true, true]);
    }

    #[test]
    fn test_is_grid_table_top_rejects_a_line_of_only_plus_signs() {
        // Given — a section overline or transition
        let line = "++++++";

        // When
        let accepted = is_grid_table_top(line);

        // Then
        assert!(!accepted);
    }

    #[test]
    fn test_is_grid_table_top_rejects_a_line_not_opening_with_plus_dash() {
        // Given
        let line = "++---+";

        // When
        let accepted = is_grid_table_top(line);

        // Then
        assert!(!accepted);
    }

    #[test]
    fn test_is_grid_table_top_rejects_a_line_not_closing_with_dash_plus() {
        // Given
        let line = "+---++";

        // When
        let accepted = is_grid_table_top(line);

        // Then
        assert!(!accepted);
    }

    #[test]
    fn test_is_grid_table_top_rejects_a_line_shorter_than_the_pattern() {
        // Given
        let line = "+-+";

        // When
        let accepted = is_grid_table_top(line);

        // Then
        assert!(!accepted);
    }

    #[test]
    fn test_is_grid_table_top_rejects_an_equals_border() {
        // Given — only a header separator may use `=`
        let line = "+===+===+";

        // When
        let accepted = is_grid_table_top(line);

        // Then
        assert!(!accepted);
    }

    // --- is_header_separator ---

    #[test]
    fn test_is_header_separator_accepts_equals_borders() {
        // Given
        let lines = ["+===+===+", "+=+=+"];

        // When
        let accepted = lines.map(is_header_separator);

        // Then
        assert_eq!(accepted, [true, true]);
    }

    #[test]
    fn test_is_header_separator_rejects_other_lines() {
        // Given a row border, one mixing in dashes, cell text holding a `=`,
        // a line of only corners and one shorter than the pattern
        let lines = ["+---+---+", "+===+---+", "|===|===+", "+++++", "+=+"];

        // When
        let accepted = lines.map(is_header_separator);

        // Then
        assert_eq!(accepted, [false; 5]);
    }

    // --- extract_cell_text ---

    const ONE_CELL: CellBorders = CellBorders {
        top: 0,
        left: 0,
        bottom: 3,
        right: 6,
    };

    #[test]
    fn test_extract_cell_text_strips_shared_margin() {
        let grid: Vec<Vec<char>> = vec![
            "+-----+".chars().collect(),
            "|  hi |".chars().collect(),
            "|  yo |".chars().collect(),
            "+-----+".chars().collect(),
        ];
        let cell = extract_cell_text(&grid, ONE_CELL);

        assert_eq!(cell.lines, vec!["hi".to_string(), "yo".to_string()]);
        // Two spaces of margin were stripped, and no blank line preceded the
        // content — both are what a position inside the cell is offset by.
        assert_eq!(cell.column_offset, 2);
        assert_eq!(cell.first_line_offset, 0);
    }

    #[test]
    fn test_extract_cell_text_trims_leading_and_trailing_blank_lines() {
        let grid: Vec<Vec<char>> = vec![
            "+-----+".chars().collect(),
            "|     |".chars().collect(),
            "| hi  |".chars().collect(),
            "|     |".chars().collect(),
            "+-----+".chars().collect(),
        ];
        let cell = extract_cell_text(
            &grid,
            CellBorders {
                bottom: 4,
                ..ONE_CELL
            },
        );

        assert_eq!(cell.lines, vec!["hi".to_string()]);
        // The one dropped blank line must be counted, or every diagnostic
        // inside this cell would point one line too high.
        assert_eq!(cell.first_line_offset, 1);
    }

    #[test]
    fn test_normalize_cell_lines_reports_no_offsets_for_flush_content() {
        // Given a rectangle with neither a margin nor leading blank lines
        let cell_lines = vec!["hi".to_string(), "yo".to_string()];

        // When
        let cell = normalize_cell_lines(cell_lines);

        // Then
        assert_eq!(cell.first_line_offset, 0);
        assert_eq!(cell.column_offset, 0);
    }
}
