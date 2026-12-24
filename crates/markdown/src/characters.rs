//! The character classes of the grammar (markdown-it's `common/utils.py`).

/// The characters trimmed from the text of headings and paragraphs: ASCII
/// whitespace only, since a no-break or ideographic space is text.
pub(crate) const ASCII_TRIM: [char; 4] = [' ', '\t', '\n', '\r'];

/// Whether `byte` is one of the two characters that indent and separate.
pub(crate) const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// How many columns a tab takes at `column`: up to the next multiple of 4.
pub(crate) const fn tab_width(column: usize) -> usize {
    4 - column % 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_space_knows_space_and_tab_only() {
        // Given / When
        let spaces: Vec<u8> = (0..=127).filter(|&byte| is_space(byte)).collect();

        // Then
        assert_eq!(spaces, [b'\t', b' ']);
    }

    #[test]
    fn test_tab_width_reaches_the_next_stop() {
        // Given / When
        let widths = [0, 1, 3, 4].map(tab_width);

        // Then
        assert_eq!(widths, [4, 3, 1, 4]);
    }
}
