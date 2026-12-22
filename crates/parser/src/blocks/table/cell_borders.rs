//! Finding a grid table's cells by tracing their borders.
//!
//! A port of docutils' `GridTableParser`: starting from the table's top-left
//! corner, each cell is the smallest rectangle whose four sides are drawn —
//! `-` along the top and bottom, `|` along the left and right, `+` where they
//! meet — and its top-right and bottom-left corners are where further cells
//! may start. Only border characters are ever looked at, so a `|`, `+` or `-`
//! in a cell's text is text wherever it stands.

use std::collections::BTreeSet;

/// One cell's rectangle, in rows and columns of the character grid. All four
/// sides are border characters; the content lies strictly between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CellBorders {
    pub(super) top: usize,
    pub(super) left: usize,
    pub(super) bottom: usize,
    pub(super) right: usize,
}

/// The cells tiling a whole table, and the row and column boundaries they are
/// counted in.
#[derive(Debug)]
pub(super) struct TracedCells {
    /// Sorted by top, then left.
    cells: Vec<CellBorders>,
    /// Every grid row at which a table row starts or ends.
    row_bounds: BTreeSet<usize>,
    /// Every grid column at which a table column starts or ends.
    col_bounds: BTreeSet<usize>,
}

/// Where a table stops being made of closed cells: no cell's borders cover
/// the text starting at this corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UnclosedCell {
    pub(super) top: usize,
    pub(super) left: usize,
}

impl TracedCells {
    /// The cells of each table row, left to right. A row is empty when every
    /// position in it is covered by a cell spanning down from above.
    pub(super) fn rows(&self) -> impl Iterator<Item = Vec<CellBorders>> + '_ {
        let last = self.row_bounds.last().copied();
        self.row_bounds
            .iter()
            .filter(move |&&top| Some(top) != last)
            .map(|&top| {
                self.cells
                    .iter()
                    .filter(|cell| cell.top == top)
                    .copied()
                    .collect()
            })
    }

    /// How many table rows end at or above grid row `row`.
    pub(super) fn rows_above(&self, row: usize) -> usize {
        self.row_bounds.range(..=row).count().saturating_sub(1)
    }

    pub(super) fn colspan(&self, cell: CellBorders) -> usize {
        self.col_bounds.range(cell.left + 1..=cell.right).count()
    }

    pub(super) fn rowspan(&self, cell: CellBorders) -> usize {
        self.row_bounds.range(cell.top + 1..=cell.bottom).count()
    }
}

/// Traces every cell of `grid`, whose rows must all be equally long, with a
/// `+` in the top-left corner.
///
/// Fails when the cells found leave a part of the table uncovered, or overlap.
pub(super) fn trace_cells(grid: &[Vec<char>]) -> Result<TracedCells, UnclosedCell> {
    let bottom = grid.len() - 1;
    let right = grid[0].len() - 1;
    // For each text column, the border row down to which cells cover it.
    let mut covered = vec![0; right];
    let mut traced = TracedCells {
        cells: Vec::new(),
        row_bounds: BTreeSet::from([0]),
        col_bounds: BTreeSet::from([0]),
    };

    // Ordered, so corners are taken top to bottom, then left to right.
    let mut corners = BTreeSet::from([(0, 0)]);
    while let Some((top, left)) = corners.pop_first() {
        if top == bottom || left == right || top < covered[left] {
            continue;
        }
        let Some(cell) = trace_cell(grid, top, left) else {
            continue;
        };
        let covered_elsewhere = (left..cell.right).find(|&col| covered[col] != top);
        if let Some(col) = covered_elsewhere {
            return Err(UnclosedCell {
                top: top.min(covered[col]),
                left: col,
            });
        }
        covered[left..cell.right].fill(cell.bottom);
        traced.add(grid, cell);
        corners.extend([(top, cell.right), (cell.bottom, left)]);
    }

    let uncovered = covered
        .iter()
        .enumerate()
        .filter(|&(_, &row)| row != bottom)
        .min_by_key(|&(_, &row)| row);
    match uncovered {
        Some((left, &top)) => Err(UnclosedCell { top, left }),
        None => Ok(traced),
    }
}

impl TracedCells {
    /// Records `cell`, and a boundary at every `+` on its sides: there a
    /// neighbouring cell starts or ends, which is what makes this one span.
    fn add(&mut self, grid: &[Vec<char>], cell: CellBorders) {
        let CellBorders {
            top,
            left,
            bottom,
            right,
        } = cell;
        self.col_bounds.extend(
            (left + 1..=right).filter(|&col| grid[top][col] == '+' || grid[bottom][col] == '+'),
        );
        self.row_bounds.extend(
            (top + 1..=bottom).filter(|&row| grid[row][left] == '+' || grid[row][right] == '+'),
        );
        self.cells.push(cell);
    }
}

/// The smallest closed rectangle whose top-left corner is the `+` at
/// (`top`, `left`): the nearest top-right corner that closes, and for it the
/// nearest bottom.
fn trace_cell(grid: &[Vec<char>], top: usize, left: usize) -> Option<CellBorders> {
    for right in left + 1..grid[top].len() {
        match grid[top][right] {
            '+' => {
                if let Some(bottom) = trace_bottom(grid, top, left, right) {
                    return Some(CellBorders {
                        top,
                        left,
                        bottom,
                        right,
                    });
                }
            }
            '-' => {}
            _ => return None,
        }
    }
    None
}

/// Follows a cell's right side down from its top-right corner to the first
/// row at which its bottom and left sides are drawn too.
fn trace_bottom(grid: &[Vec<char>], top: usize, left: usize, right: usize) -> Option<usize> {
    for bottom in top + 1..grid.len() {
        match grid[bottom][right] {
            '+' => {
                if is_closed_below(grid, top, left, bottom, right) {
                    return Some(bottom);
                }
            }
            '|' => {}
            _ => return None,
        }
    }
    None
}

/// Whether a cell's bottom side runs from `right` back to a corner at `left`,
/// and its left side from there up to `top`.
fn is_closed_below(
    grid: &[Vec<char>],
    top: usize,
    left: usize,
    bottom: usize,
    right: usize,
) -> bool {
    grid[bottom][left] == '+'
        && grid[bottom][left + 1..right]
            .iter()
            .all(|c| matches!(c, '+' | '-'))
        && grid[top + 1..bottom]
            .iter()
            .all(|row| matches!(row[left], '+' | '|'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(lines: &[&str]) -> Vec<Vec<char>> {
        lines.iter().map(|line| line.chars().collect()).collect()
    }

    fn cell(top: usize, left: usize, bottom: usize, right: usize) -> CellBorders {
        CellBorders {
            top,
            left,
            bottom,
            right,
        }
    }

    /// Each row's cells as `(left, colspan, rowspan)`.
    fn spans(traced: &TracedCells) -> Vec<Vec<(usize, usize, usize)>> {
        traced
            .rows()
            .map(|row| {
                row.into_iter()
                    .map(|c| (c.left, traced.colspan(c), traced.rowspan(c)))
                    .collect()
            })
            .collect()
    }

    // --- trace_cells ---

    #[test]
    fn test_trace_cells_tiles_a_plain_table() {
        // Given
        let grid = grid(&["+--+--+", "|a |b |", "+--+--+", "|c |d |", "+--+--+"]);

        // When
        let traced = trace_cells(&grid).expect("closed cells");

        // Then
        assert_eq!(
            spans(&traced),
            vec![vec![(0, 1, 1), (3, 1, 1)], vec![(0, 1, 1), (3, 1, 1)]]
        );
    }

    #[test]
    fn test_trace_cells_ignores_border_characters_in_text() {
        // Given a `|`, a `+` and a run of `-` inside cells, the `|` in line
        // with the column boundary of the row below
        let grid = grid(&[
            "+-----+", "|a | b|", "|+ -- |", "+--+--+", "|c |d |", "+--+--+",
        ]);

        // When
        let traced = trace_cells(&grid).expect("closed cells");

        // Then
        assert_eq!(
            spans(&traced),
            vec![vec![(0, 2, 1)], vec![(0, 1, 1), (3, 1, 1)]]
        );
    }

    #[test]
    fn test_trace_cells_counts_a_row_span() {
        // Given a right cell beside two left ones
        let grid = grid(&["+--+--+", "|a |b |", "+--+  |", "|c |  |", "+--+--+"]);

        // When
        let traced = trace_cells(&grid).expect("closed cells");

        // Then
        assert_eq!(
            spans(&traced),
            vec![vec![(0, 1, 1), (3, 1, 2)], vec![(0, 1, 1)]]
        );
    }

    #[test]
    fn test_trace_cells_keeps_a_row_no_cell_starts_in() {
        // Given a `+` on a vertical border where no cell ends
        let grid = grid(&["+--+--+", "|a |b |", "|  +  |", "|  |  |", "+--+--+"]);

        // When
        let traced = trace_cells(&grid).expect("closed cells");

        // Then — as in docutils, it is a row boundary both cells span
        assert_eq!(spans(&traced), vec![vec![(0, 1, 2), (3, 1, 2)], Vec::new()]);
    }

    #[test]
    fn test_trace_cells_reports_the_corner_of_an_unclosed_cell() {
        // Given a second row whose bottom border breaks off
        let grid = grid(&["+--+--+", "|a |b |", "+--+--+", "|c |d |", "+- +--+"]);

        // When
        let result = trace_cells(&grid);

        // Then
        assert_eq!(result.unwrap_err(), UnclosedCell { top: 2, left: 0 });
    }

    #[test]
    fn test_trace_cells_reports_overlapping_cells() {
        // Given a cell `b` whose bottom border breaks off, so the cell below
        // `a` closes across columns `b` has not been traced in
        let grid = grid(&[
            "+--+-----+",
            "|a |b    |",
            "+--+--+| +",
            "|d    |e |",
            "+-----+--+",
        ]);

        // When
        let result = trace_cells(&grid);

        // Then — `b` is the culprit
        assert_eq!(result.unwrap_err(), UnclosedCell { top: 0, left: 3 });
    }

    // --- rows_above ---

    #[test]
    fn test_rows_above_counts_the_rows_ending_by_a_border() {
        // Given
        let grid = grid(&["+--+", "|a |", "+--+", "|b |", "+--+"]);
        let traced = trace_cells(&grid).expect("closed cells");

        // When
        let counts = [0, 2, 4].map(|row| traced.rows_above(row));

        // Then
        assert_eq!(counts, [0, 1, 2]);
    }

    // --- trace_cell ---

    #[test]
    fn test_trace_cell_passes_a_corner_that_does_not_close() {
        // Given a `+` in the top border with no side below it
        let grid = grid(&["+--+--+", "|a  b |", "+-----+"]);

        // When
        let traced = trace_cell(&grid, 0, 0);

        // Then
        assert_eq!(traced, Some(cell(0, 0, 2, 6)));
    }

    #[test]
    fn test_trace_cell_finds_none_where_the_top_side_breaks_off() {
        // Given
        let grid = grid(&["+-- --+", "|a    |", "+-----+"]);

        // When
        let traced = trace_cell(&grid, 0, 0);

        // Then
        assert_eq!(traced, None);
    }

    // --- trace_bottom ---

    #[test]
    fn test_trace_bottom_passes_a_corner_of_the_neighbouring_cell() {
        // Given a right side with a `+` where only the right neighbour ends
        let grid = grid(&["+--+--+", "|a |b |", "|  +--+", "|  |c |", "+--+--+"]);

        // When
        let bottom = trace_bottom(&grid, 0, 0, 3);

        // Then
        assert_eq!(bottom, Some(4));
    }

    #[test]
    fn test_trace_bottom_finds_none_where_the_right_side_breaks_off() {
        // Given
        let grid = grid(&["+--+", "|a  ", "+--+"]);

        // When
        let bottom = trace_bottom(&grid, 0, 0, 3);

        // Then
        assert_eq!(bottom, None);
    }

    // --- is_closed_below ---

    #[test]
    fn test_is_closed_below_wants_a_corner_a_bottom_and_a_left_side() {
        // Given a closed cell, then one lacking each in turn
        let closed = grid(&["+--+", "|a |", "+--+"]);
        let no_corner = grid(&["+--+", "|a |", "|--+"]);
        let no_bottom = grid(&["+--+", "|a |", "+- +"]);
        let no_left = grid(&["+--+", " a |", "+--+"]);

        // When
        let results = [&closed, &no_corner, &no_bottom, &no_left]
            .map(|grid| is_closed_below(grid, 0, 0, 2, 3));

        // Then
        assert_eq!(results, [true, false, false, false]);
    }
}
