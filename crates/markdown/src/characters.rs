//! The character classes of the grammar (markdown-it's `common/utils.py`).

use unicode_general_category::{GeneralCategory, get_general_category};

/// The characters trimmed from the text of headings and paragraphs: ASCII
/// whitespace only, since a no-break or ideographic space is text.
pub(crate) const ASCII_TRIM: [char; 4] = [' ', '\t', '\n', '\r'];

/// Whether `byte` is one of the two characters that indent and separate.
pub(crate) const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Whether `character` is whitespace in a link label, where Unicode spaces
/// count too.
pub(crate) const fn is_label_space(character: char) -> bool {
    matches!(
        character,
        '\t'..='\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// Whether Python's `str.strip` removes `character`, as it does around a link
/// destination.
pub(crate) fn is_stripped_by_python(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{1c}'..='\u{1f}')
}

/// Whether `character` is whitespace beside a run of `*` or `_`
/// (`isWhiteSpace`).
pub(crate) const fn is_whitespace(character: char) -> bool {
    is_label_space(character) && !matches!(character, '\u{2028}' | '\u{2029}')
}

/// Whether `character` is punctuation beside a run of `*` or `_`: of one of
/// Unicode's categories for punctuation or symbols (`isPunctChar`, which
/// includes `isMdAsciiPunct`).
pub(crate) fn is_punctuation(character: char) -> bool {
    use GeneralCategory as Category;
    if character.is_ascii() {
        return character.is_ascii_punctuation();
    }
    matches!(
        get_general_category(character),
        Category::ConnectorPunctuation
            | Category::DashPunctuation
            | Category::OpenPunctuation
            | Category::ClosePunctuation
            | Category::InitialPunctuation
            | Category::FinalPunctuation
            | Category::OtherPunctuation
            | Category::MathSymbol
            | Category::CurrencySymbol
            | Category::ModifierSymbol
            | Category::OtherSymbol
    )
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
    fn test_is_label_space_leaves_out_separators_that_are_text() {
        // Given
        let spaces = ['\n', '\u{b}', '\u{a0}', '\u{2003}', '\u{3000}'];
        let text = ['a', '\u{1c}', '\u{85}', '\u{200b}', '\u{feff}'];

        // When / Then
        assert!(spaces.into_iter().all(is_label_space));
        assert!(!text.into_iter().any(is_label_space));
    }

    #[test]
    fn test_is_stripped_by_python_includes_the_ascii_separators() {
        // Given
        let stripped = [' ', '\u{1c}', '\u{1f}', '\u{85}', '\u{a0}'];
        let kept = ['a', '\u{1b}', '\u{200b}', '\u{feff}'];

        // When / Then
        assert!(stripped.into_iter().all(is_stripped_by_python));
        assert!(!kept.into_iter().any(is_stripped_by_python));
    }

    #[test]
    fn test_is_whitespace_leaves_out_line_separators() {
        // Given / When / Then
        assert!(
            [' ', '\n', '\u{a0}', '\u{3000}']
                .into_iter()
                .all(is_whitespace)
        );
        assert!(!['a', '\u{2028}', '\u{200b}'].into_iter().any(is_whitespace));
    }

    #[test]
    fn test_is_punctuation_includes_symbols() {
        // Given
        let punctuation = ['!', '$', '~', '_', '«', '—', '€', '©', '¨', '∞', '（', '。'];
        let other = ['a', '1', ' ', '\n', 'é', '\u{301}', '\u{a0}'];

        // When / Then
        assert!(punctuation.into_iter().all(is_punctuation));
        assert!(!other.into_iter().any(is_punctuation));
    }

    #[test]
    fn test_tab_width_reaches_the_next_stop() {
        // Given / When
        let widths = [0, 1, 3, 4].map(tab_width);

        // Then
        assert_eq!(widths, [4, 3, 1, 4]);
    }
}
