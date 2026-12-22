//! One entry of the comma-separated line lists `:lines:` and
//! `:emphasize-lines:` take, as Sphinx's `parse_line_num_spec` reads it.

use std::fmt;
use std::num::NonZeroUsize;
use std::ops::RangeInclusive;

/// Why an entry of a line list names no lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineRangeError {
    /// A lone `-`.
    NamesNeitherEnd,
    /// Something other than a number of one or more, since line zero is not a
    /// thing an author can mean.
    NotALineNumber,
    /// A range like `4-2`.
    EndsBeforeItBegins,
}

/// What is wrong with the entry, to follow its text in a message.
impl fmt::Display for LineRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NamesNeitherEnd => "names neither end",
            Self::NotALineNumber => "is not a positive line number",
            Self::EndsBeforeItBegins => "ends before it begins",
        })
    }
}

/// Reads `4`, `3-5`, `-5` or `3-` into the 1-based lines it names among
/// `total`.
///
/// `-5` starts at line 1 and `3-` runs to the last line. An open end never
/// falls below its start, so `9-` on 5 lines names line 9, which the caller
/// then reports as past the end, as Sphinx does.
pub(super) fn parse_line_range(
    entry: &str,
    total: usize,
) -> Result<RangeInclusive<usize>, LineRangeError> {
    let (first, last) = match entry.split_once('-') {
        None => {
            let line = parse_line_number(entry)?;
            (line, line)
        }
        Some((first, last)) => match (first.trim(), last.trim()) {
            ("", "") => return Err(LineRangeError::NamesNeitherEnd),
            ("", last) => (1, parse_line_number(last)?),
            (first, "") => {
                let first = parse_line_number(first)?;
                (first, first.max(total))
            }
            (first, last) => (parse_line_number(first)?, parse_line_number(last)?),
        },
    };
    if last < first {
        return Err(LineRangeError::EndsBeforeItBegins);
    }
    Ok(first..=last)
}

/// One line number of an entry.
fn parse_line_number(text: &str) -> Result<usize, LineRangeError> {
    text.trim()
        .parse::<NonZeroUsize>()
        .map(NonZeroUsize::get)
        .map_err(|_| LineRangeError::NotALineNumber)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_line_range_reads_a_line_and_a_range() {
        // Given / When / Then
        assert_eq!(parse_line_range("4", 5), Ok(4..=4));
        assert_eq!(parse_line_range("2 - 4", 5), Ok(2..=4));
        assert_eq!(parse_line_range("2-9", 5), Ok(2..=9));
    }

    #[test]
    fn test_parse_line_range_fills_in_an_open_end() {
        // Given / When / Then
        assert_eq!(parse_line_range("-3", 5), Ok(1..=3));
        assert_eq!(parse_line_range("3-", 5), Ok(3..=5));
        assert_eq!(parse_line_range("9-", 5), Ok(9..=9));
    }

    #[test]
    fn test_parse_line_range_refuses_what_names_no_lines() {
        // Given / When / Then
        assert_eq!(
            parse_line_range("-", 5),
            Err(LineRangeError::NamesNeitherEnd)
        );
        assert_eq!(
            parse_line_range("4-2", 5),
            Err(LineRangeError::EndsBeforeItBegins)
        );
        for entry in ["0", "two", "0-3", "1-2-3"] {
            assert_eq!(
                parse_line_range(entry, 5),
                Err(LineRangeError::NotALineNumber),
                "{entry}"
            );
        }
    }

    #[test]
    fn test_a_line_range_error_says_what_is_wrong_with_the_entry() {
        // Given / When / Then
        for (error, text) in [
            (LineRangeError::NamesNeitherEnd, "names neither end"),
            (
                LineRangeError::NotALineNumber,
                "is not a positive line number",
            ),
            (LineRangeError::EndsBeforeItBegins, "ends before it begins"),
        ] {
            assert_eq!(error.to_string(), text);
        }
    }

    #[test]
    fn test_parse_line_number_counts_from_one() {
        // Given / When / Then
        assert_eq!(parse_line_number(" 1 "), Ok(1));
        assert_eq!(parse_line_number("0"), Err(LineRangeError::NotALineNumber));
    }
}
