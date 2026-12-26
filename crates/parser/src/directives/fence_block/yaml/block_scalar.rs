//! Values written as a block, `|` and `>` (`_scan_block_scalar`).

use super::stream::{Place, Stream, YamlError, shown};
use super::tokens::Scalar;
use super::value::ValueText;

/// What becomes of the line endings at the end of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chomping {
    /// All but one go.
    Clip,
    /// `-`: all go.
    Strip,
    /// `+`: all stay.
    Keep,
}

/// The block whose `style`, `|` or `>`, is the next character.
///
/// The value lines hold its text without the line ending of the last, which
/// says nothing to a directive, whose options have no trailing blanks in RST.
pub(super) fn scan_block_scalar(stream: &mut Stream<'_>, style: char) -> Result<Scalar, YamlError> {
    let folded = style == '>';
    stream.take(1);
    let (chomping, written_indent) = scan_indicators(stream)?;
    skip_header_rest(stream)?;
    let header_end = stream.place();
    stream.take_line_break();

    let (mut breaks, indent) = match written_indent {
        Some(indent) => (take_breaks(stream, indent), indent),
        None => find_indent(stream),
    };
    let mut text = ValueText::default();
    let mut end = header_end;
    let mut last_break = None;
    while stream.column() == indent && stream.peek().is_some() {
        for &place in &breaks {
            text.break_line(place);
        }
        let starts_blank = matches!(stream.peek(), Some(' ' | '\t'));
        let place = stream.place();
        text.push(&stream.take_while(|_| true), place);
        end = stream.place();
        last_break = stream.take_line_break().then_some(end);
        breaks = take_breaks(stream, indent);
        if stream.column() != indent || stream.peek().is_none() {
            break;
        }
        let goes_on_blank = matches!(stream.peek(), Some(' ' | '\t'));
        if !folded || starts_blank || goes_on_blank {
            text.break_line(end);
        } else if breaks.is_empty() {
            text.push(" ", end);
        }
    }
    if chomping == Chomping::Keep {
        for place in last_break.into_iter().chain(breaks) {
            text.break_line(place);
        }
    }
    Ok((text, end))
}

/// `_scan_block_scalar_indicators`: the `+`, `-` and digit behind the style, in
/// either order.
fn scan_indicators(stream: &mut Stream<'_>) -> Result<(Chomping, Option<usize>), YamlError> {
    let mut chomping = scan_chomping(stream);
    let indent = scan_indent_digit(stream)?;
    if chomping.is_none() {
        chomping = scan_chomping(stream);
    }
    match stream.peek() {
        None | Some(' ' | '\n') => Ok((chomping.unwrap_or(Chomping::Clip), indent)),
        character => Err(stream.error(format!(
            "expected chomping or indentation indicators, but found {}",
            shown(character)
        ))),
    }
}

fn scan_chomping(stream: &mut Stream<'_>) -> Option<Chomping> {
    let chomping = match stream.peek()? {
        '+' => Chomping::Keep,
        '-' => Chomping::Strip,
        _ => return None,
    };
    stream.take(1);
    Some(chomping)
}

fn scan_indent_digit(stream: &mut Stream<'_>) -> Result<Option<usize>, YamlError> {
    let digit = stream.peek().and_then(|character| character.to_digit(10));
    if digit == Some(0) {
        return Err(stream.error("expected indentation indicator in the range 1-9, but found 0"));
    }
    if digit.is_some() {
        stream.take(1);
    }
    Ok(digit.and_then(|digit| usize::try_from(digit).ok()))
}

/// Skips what may stand behind the indicators: blanks and a comment.
fn skip_header_rest(stream: &mut Stream<'_>) -> Result<(), YamlError> {
    stream.take_while(|character| character == ' ');
    stream.skip_comment();
    match stream.peek() {
        None | Some('\n') => Ok(()),
        character => Err(stream.error(format!(
            "expected a comment or a line break, but found {}",
            shown(character)
        ))),
    }
}

/// `_scan_block_scalar_indentation`: the empty lines above the text, and how
/// far it is indented.
fn find_indent(stream: &mut Stream<'_>) -> (Vec<Place>, usize) {
    let mut breaks = Vec::new();
    let mut deepest = 1;
    loop {
        stream.take_while(|character| character == ' ');
        deepest = deepest.max(stream.column());
        let place = stream.place();
        if !stream.take_line_break() {
            return (breaks, deepest);
        }
        breaks.push(place);
    }
}

/// `_scan_block_scalar_breaks`: the empty lines before the next text, whose
/// indentation is taken too.
fn take_breaks(stream: &mut Stream<'_>, indent: usize) -> Vec<Place> {
    let mut breaks = Vec::new();
    loop {
        while stream.column() < indent && stream.peek() == Some(' ') {
            stream.take(1);
        }
        let place = stream.place();
        if !stream.take_line_break() {
            return breaks;
        }
        breaks.push(place);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::test_support::lines;
    use super::*;

    /// The text of `written`, a block scalar starting with its style.
    fn scanned(written: &str) -> Result<String, String> {
        let lines = lines(written);
        let style = written.chars().next().unwrap();
        scan_block_scalar(&mut Stream::new(&lines), style)
            .map(|(text, _)| text.joined())
            .map_err(|error| error.problem)
    }

    #[test]
    fn test_scan_block_scalar_keeps_or_folds_the_lines() {
        for (written, expected) in [
            ("|\n a\n  b\n\n c\nk: v", "a\n b\n\nc"),
            (">\n a\n b\n\n c\n   d\n e", "a b\nc\n  d\ne"),
            ("|\n\n a", "\na"),
            ("|2\n   a\n  b", " a\nb"),
            ("| # x\n a", "a"),
            ("|+\n a\n\n", "a\n\n"),
            ("|-1\n a\n\n", "a"),
            ("|\nk: v", ""),
            ("|", ""),
        ] {
            // Given / When / Then
            assert_eq!(scanned(written).as_deref(), Ok(expected), "{written:?}");
        }
    }

    #[test]
    fn test_scan_block_scalar_refuses_a_wrong_header() {
        for (written, expected) in [
            (
                "|0",
                "expected indentation indicator in the range 1-9, but found 0",
            ),
            (
                "|x",
                "expected chomping or indentation indicators, but found 'x'",
            ),
            ("| x", "expected a comment or a line break, but found 'x'"),
        ] {
            // Given / When / Then
            assert_eq!(scanned(written).unwrap_err(), expected, "{written:?}");
        }
    }

    #[test]
    fn test_scan_indicators_takes_either_order() {
        for (written, expected) in [
            ("", (Chomping::Clip, None)),
            ("+2", (Chomping::Keep, Some(2))),
            ("2-", (Chomping::Strip, Some(2))),
        ] {
            // Given
            let lines = lines(written);

            // When / Then
            assert_eq!(
                scan_indicators(&mut Stream::new(&lines)),
                Ok(expected),
                "{written}"
            );
        }
    }

    #[test]
    fn test_scan_block_scalar_places_each_line() {
        // Given
        let lines = lines("|\n  a\n  b");

        // When
        let (text, end) = scan_block_scalar(&mut Stream::new(&lines), '|').unwrap();

        // Then
        let places: Vec<_> = text
            .into_lines()
            .iter()
            .map(|line| (line.line_index, line.column))
            .collect();
        assert_eq!((places, end), (vec![(1, 2), (2, 2)], (2, 3)));
    }

    #[test]
    fn test_find_indent_and_take_breaks_skip_empty_lines() {
        // Given
        let lines = lines("\n  a\n\n  b");
        let mut stream = Stream::new(&lines);

        // When / Then
        assert_eq!(find_indent(&mut stream), (vec![(0, 0)], 2));
        stream.take(1);
        stream.take_line_break();
        assert_eq!(take_breaks(&mut stream, 2), [(2, 0)]);
        assert_eq!(stream.peek(), Some('b'));
    }
}
