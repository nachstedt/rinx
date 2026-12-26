//! Keys and values between quotes (`_scan_flow_scalar`).

use super::stream::{Place, Stream, YamlError, shown};
use super::tokens::{Scalar, take_empty_lines};
use super::value::ValueText;

/// The scalar whose opening `quote` is the next character.
pub(super) fn scan_quoted(stream: &mut Stream<'_>, quote: char) -> Result<Scalar, YamlError> {
    let mut text = ValueText::default();
    stream.take(1);
    loop {
        scan_characters(stream, quote, &mut text)?;
        if stream.peek() == Some(quote) {
            stream.take(1);
            return Ok((text, stream.place()));
        }
        scan_blanks(stream, &mut text)?;
    }
}

/// `_scan_flow_scalar_non_spaces`: all up to a blank or the closing quote.
fn scan_characters(
    stream: &mut Stream<'_>,
    quote: char,
    text: &mut ValueText,
) -> Result<(), YamlError> {
    loop {
        let place = stream.place();
        let plain =
            stream.take_while(|character| !matches!(character, '\'' | '"' | '\\' | ' ' | '\t'));
        text.push(&plain, place);
        let place = stream.place();
        match stream.peek() {
            Some('\'') if quote == '\'' && stream.peek_at(1) == Some('\'') => {
                stream.take(2);
                text.push_escape('\'', place);
            }
            Some('\\') if quote == '"' => scan_escape(stream, place, text)?,
            Some(character @ ('\'' | '"' | '\\')) if character != quote => {
                text.push(&stream.take(1), place);
            }
            _ => return Ok(()),
        }
    }
}

/// The escape whose backslash, at `place`, is the next character.
fn scan_escape(
    stream: &mut Stream<'_>,
    place: Place,
    text: &mut ValueText,
) -> Result<(), YamlError> {
    stream.take(1);
    let named = stream.peek();
    if named == Some('\n') {
        // The line goes on below, without a blank.
        stream.take_line_break();
        for place in take_empty_lines(stream, is_blank) {
            text.break_line(place);
        }
        return Ok(());
    }
    if let Some(character) = named.and_then(replacement) {
        stream.take(1);
        text.push_escape(character, place);
        return Ok(());
    }
    let Some(length) = named.and_then(code_length) else {
        return Err(stream.error(format!("found unknown escape character {}", shown(named))));
    };
    stream.take(1);
    let is_digit = |at: &usize| {
        stream
            .peek_at(*at)
            .is_some_and(|digit| digit.is_ascii_hexdigit())
    };
    let digits = (0..length).take_while(is_digit).count();
    if digits < length {
        return Err(stream.error(format!(
            "expected escape sequence of {length} hexadecimal numbers, but found {}",
            shown(stream.peek_at(digits))
        )));
    }
    let digits = stream.take(length);
    let character = u32::from_str_radix(&digits, 16)
        .ok()
        .and_then(char::from_u32)
        // Python's strings hold surrogates, and `chr` fails beyond the last
        // character; neither is a text here.
        .unwrap_or(char::REPLACEMENT_CHARACTER);
    text.push_escape(character, place);
    Ok(())
}

/// `_scan_flow_scalar_spaces`: the blanks between two words.
fn scan_blanks(stream: &mut Stream<'_>, text: &mut ValueText) -> Result<(), YamlError> {
    let place = stream.place();
    let blanks = stream.take_while(is_blank);
    match stream.peek() {
        None => return Err(stream.error("found unexpected end of stream")),
        Some('\n') => {
            let place = stream.place();
            stream.take_line_break();
            let breaks = take_empty_lines(stream, is_blank);
            if breaks.is_empty() {
                text.push(" ", place);
            }
            for place in breaks {
                text.break_line(place);
            }
        }
        Some(_) => text.push(&blanks, place),
    }
    Ok(())
}

const fn is_blank(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

/// What `\` and `character` stand for (`_ESCAPE_REPLACEMENTS`).
const fn replacement(character: char) -> Option<char> {
    Some(match character {
        // A NUL is no text here, as in Markdown.
        '0' => char::REPLACEMENT_CHARACTER,
        'a' => '\x07',
        'b' => '\x08',
        't' | '\t' => '\t',
        'n' => '\n',
        'v' => '\x0b',
        'f' => '\x0c',
        'r' => '\r',
        'e' => '\x1b',
        ' ' => ' ',
        '"' => '"',
        '\\' => '\\',
        '/' => '/',
        'N' => '\u{85}',
        '_' => '\u{a0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        _ => return None,
    })
}

/// How many hexadecimal digits follow `\` and `character` (`_ESCAPE_CODES`).
const fn code_length(character: char) -> Option<usize> {
    match character {
        'x' => Some(2),
        'u' => Some(4),
        'U' => Some(8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::test_support::lines;
    use super::*;

    /// The text of `written`, a quoted scalar.
    fn scanned(written: &str) -> Result<String, String> {
        let lines = lines(written);
        let quote = written.chars().next().unwrap();
        scan_quoted(&mut Stream::new(&lines), quote)
            .map(|(text, _)| text.joined())
            .map_err(|error| error.problem)
    }

    #[test]
    fn test_scan_quoted_reads_either_quote() {
        for (written, expected) in [
            ("'a'", "a"),
            ("''", ""),
            ("'a  b'", "a  b"),
            ("'it''s \"\\n\"'", "it's \"\\n\""),
            ("\"it's\"", "it's"),
            ("\"a\n  b\"", "a b"),
            ("\"a \n\n  b\"", "a\nb"),
            ("\"a\\\n  b\"", "ab"),
            (r#""\x41\u00e9\U0001F600\t\"\\""#, "Aé😀\t\"\\"),
            (r#""\ud800""#, "\u{fffd}"),
        ] {
            // Given / When / Then
            assert_eq!(scanned(written).as_deref(), Ok(expected), "{written}");
        }
    }

    #[test]
    fn test_scan_quoted_refuses_what_it_cannot_read() {
        for (written, expected) in [
            ("'a", "found unexpected end of stream"),
            ("\"a b\n", "found unexpected end of stream"),
            (r#""\q""#, "found unknown escape character 'q'"),
            (
                r#""\x4""#,
                "expected escape sequence of 2 hexadecimal numbers, but found '\"'",
            ),
            (
                r#""\x"#,
                "expected escape sequence of 2 hexadecimal numbers, but found end of the options",
            ),
            (r#""\"#, "found unknown escape character end of the options"),
        ] {
            // Given / When / Then
            assert_eq!(scanned(written).unwrap_err(), expected, "{written}");
        }
    }

    #[test]
    fn test_scan_quoted_places_the_text_behind_an_escape() {
        // Given
        let lines = lines(r#""a\x41b""#);

        // When
        let (text, end) = scan_quoted(&mut Stream::new(&lines), '"').unwrap();

        // Then
        let lines = text.into_lines();
        assert_eq!(
            (lines[0].text.as_str(), lines[0].column, end),
            ("aAb", 1, (0, 8))
        );
        let jumps: Vec<_> = lines[0]
            .jumps
            .iter()
            .map(|jump| (jump.offset, jump.column))
            .collect();
        assert_eq!(jumps, [(2, 6)], "the b stands behind four characters");
    }

    #[test]
    fn test_replacement_and_code_length_follow_the_tables() {
        // Given / When / Then
        assert_eq!([replacement('n'), replacement('q')], [Some('\n'), None]);
        assert_eq!(
            ['x', 'u', 'U', 'n'].map(code_length),
            [Some(2), Some(4), Some(8), None]
        );
    }

    #[test]
    fn test_is_blank_knows_the_tab() {
        // Given / When / Then
        assert!(is_blank(' ') && is_blank('\t') && !is_blank('\n'));
    }
}
