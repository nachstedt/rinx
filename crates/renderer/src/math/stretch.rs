//! Lets a delimiter grow that `math-core` gives a size and forbids to grow.
//!
//! A command such as `\mathrel` keeps its operator from stretching, which is right
//! for `\mathrel|`. `math-core` 0.9.1 does so for `\mathrel\Big|` too: it writes
//! `stretchy="false"` next to the size, and in front of the `stretchy="true"` of
//! some delimiters. A browser takes the first of the two, and draws the delimiter
//! as small as without `\Big`. The same happens to `\mathrel\middle|`, which has no
//! size but that `stretchy="true"`.

/// How `math-core` starts an operator that may not stretch: no attribute comes
/// before this one.
const FIXED: &str = "<mo stretchy=\"false\"";

/// `mathml` with every operator free to stretch that has a size to reach, or that
/// is said to stretch as well. LaTeX in it is escaped, so it holds no such tag.
pub(super) fn stretch_sized_operators(mathml: &str) -> String {
    let mut pieces = mathml.split(FIXED);
    let mut corrected = pieces.next().unwrap_or_default().to_string();
    for piece in pieces {
        let attributes = piece.split('>').next().unwrap_or_default();
        let is_to_grow =
            attributes.contains(" minsize=\"") || attributes.contains(" stretchy=\"true\"");
        corrected.push_str(if is_to_grow { "<mo" } else { FIXED });
        corrected.push_str(piece);
    }
    corrected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_an_operator_with_a_size_or_said_to_stretch_may_stretch() {
        // Given
        let mathml = "<math><mo stretchy=\"false\" stretchy=\"true\">|</mo>\
                      <mo stretchy=\"false\" minsize=\"2em\">(</mo></math>";

        // When
        let stretched = stretch_sized_operators(mathml);

        // Then
        let expected = "<math><mo stretchy=\"true\">|</mo><mo minsize=\"2em\">(</mo></math>";
        assert_eq!(stretched, expected);
    }

    #[test]
    fn test_any_other_operator_stays_as_it_is() {
        // Given
        let mathml = "<math><mo stretchy=\"false\">(</mo><mo minsize=\"2em\">|</mo></math>";

        // When
        let stretched = stretch_sized_operators(mathml);

        // Then
        assert_eq!(stretched, mathml);
    }
}
