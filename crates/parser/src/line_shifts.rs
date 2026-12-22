//! How far each line of a table cell is written from where its display column
//! says, when wide or combining characters stand to its left.

/// For consecutive lines of the parsed text, the characters to add to a column
/// that was counted as if every character before the cell took one column.
///
/// The lines of one cell start at the same display column but, with an East
/// Asian or a combining character in a cell before it, at different
/// characters, which one offset for the whole cell cannot express.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineShifts {
    first_line: u32,
    shifts: Vec<i32>,
}

impl LineShifts {
    /// The shifts of the lines from `first_line` on, numbered as in the text
    /// being parsed.
    pub(crate) const fn new(first_line: u32, shifts: Vec<i32>) -> Self {
        Self { first_line, shifts }
    }

    /// The shift of `line`, `0` for one that has none.
    pub(crate) fn at(&self, line: u32) -> i32 {
        line.checked_sub(self.first_line)
            .and_then(|index| self.shifts.get(usize::try_from(index).ok()?))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_at_is_the_shift_of_the_line_and_zero_elsewhere() {
        // Given
        let shifts = LineShifts::new(4, vec![-1, 2]);

        // When
        let at = [3, 4, 5, 6].map(|line| shifts.at(line));

        // Then
        assert_eq!(at, [0, -1, 2, 0]);
    }
}
