//! Translating `.. csv-table::`'s dialect options into a CSV reader, and
//! running it.
//!
//! docutils builds a Python `csv.Dialect` from `:delim:`, `:quote:`,
//! `:escape:` and `:keepspace:`; this module builds the `csv` crate's
//! equivalent. The one place where the two cannot be made identical, a
//! non-ASCII delimiter, is called out at its implementation below.

use std::ops::Range;

use csv_core::ReadFieldResult;

use crate::diagnostics::Diagnostics;
use rinx_ast::{Diagnostic, DiagnosticCode, Span, TableSource};

use super::csv_text::{CsvField, CsvText};
use crate::context::ParseCtx;
use crate::directives::options::{OptionLine, directive_options};

/// The `.. csv-table::` options that shape how the data is tokenized.
///
/// Kept apart from `SharedTableOptions` (rather than widening it) because
/// none of these mean anything to a `.. list-table::`.
pub(super) struct CsvDialect {
    pub delimiter: u8,
    pub quote: u8,
    pub escape: Option<u8>,
    /// `:keepspace:` — when false (the default), leading whitespace is
    /// stripped from each field, matching docutils' `skipinitialspace`.
    pub keepspace: bool,
}

impl Default for CsvDialect {
    fn default() -> Self {
        Self {
            delimiter: b',',
            quote: b'"',
            escape: None,
            keepspace: false,
        }
    }
}

directive_options! {
    /// The four `.. csv-table::` options that shape how the data is tokenized.
    pub(super) enum CsvDialectOption {
        /// `:delim:`.
        Delim => (["delim"], Text, "The character separating fields; `tab` or `space` by name."),
        /// `:quote:`.
        Quote => (["quote"], Text, "The character quoting a field."),
        /// `:escape:`.
        Escape => (["escape"], Text, "The character escaping a quote inside a quoted field."),
        /// `:keepspace:`.
        Keepspace => (["keepspace"], Flag, "Keeps the whitespace following a delimiter."),
    }
}

impl CsvDialect {
    /// Applies one `:delim:`/`:quote:`/`:escape:`/`:keepspace:` option line.
    pub(super) fn read_option(
        &mut self,
        option: &CsvDialectOption,
        line: &OptionLine,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) {
        let span = line.span(ctx);
        match *option {
            CsvDialectOption::Delim => {
                if let Some(byte) =
                    parse_single_char_option(&line.value, "delim", diagnostics, span)
                {
                    self.delimiter = byte;
                }
            }
            CsvDialectOption::Quote => {
                if let Some(byte) =
                    parse_single_char_option(&line.value, "quote", diagnostics, span)
                {
                    self.quote = byte;
                }
            }
            CsvDialectOption::Escape => {
                if let Some(byte) =
                    parse_single_char_option(&line.value, "escape", diagnostics, span)
                {
                    self.escape = Some(byte);
                }
            }
            // A flag option: docutils' `:keepspace:` takes no value, and its
            // mere presence turns `skipinitialspace` off.
            CsvDialectOption::Keepspace => self.keepspace = true,
        }
    }
}

/// Parses a `:delim:`/`:quote:`/`:escape:` value into the single byte the CSV
/// reader wants, accepting every spelling docutils'
/// `single_char_or_whitespace_or_unicode` does: a literal character, the words
/// `space` and `tab`, and the `0x20` / `x20` / `\x20` / `u+0020` code-point
/// forms.
///
/// **Deliberate deviation from docutils:** the `csv` crate's reader is
/// byte-oriented, so a delimiter, quote or escape character outside ASCII is
/// rejected with a diagnostic instead of silently mis-splitting a multi-byte
/// character. docutils accepts any Unicode character here. Do not "fix" this
/// by truncating the character to its first UTF-8 byte — that would split
/// fields in the middle of unrelated characters.
pub(super) fn parse_single_char_option(
    raw: &str,
    option_name: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<u8> {
    let directive = TableSource::Csv.as_str();
    let Some(character) = resolve_single_char(raw) else {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvDialectInvalidChar,
            format!(
                "{directive}: :{option_name}: value '{raw}' is not a single character, \
                 'space', 'tab', or a character code such as '0x20'"
            ),
            span,
        ));
        return None;
    };
    if !character.is_ascii() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvDialectNonAscii,
            format!(
                "{directive}: :{option_name}: value '{raw}' is not supported — only ASCII \
                 delimiter, quote and escape characters can be used"
            ),
            span,
        ));
        return None;
    }
    let mut buffer = [0u8; 4];
    Some(character.encode_utf8(&mut buffer).as_bytes()[0])
}

/// Resolves the option value to the character it names, with no ASCII check.
fn resolve_single_char(raw: &str) -> Option<char> {
    let mut chars = raw.chars();
    match (chars.next(), chars.next()) {
        (Some(only), None) => return Some(only),
        (None, _) => return None,
        _ => {}
    }
    match raw.to_ascii_lowercase().as_str() {
        "space" => return Some(' '),
        "tab" => return Some('\t'),
        _ => {}
    }
    let digits = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .or_else(|| raw.strip_prefix("\\x"))
        .or_else(|| raw.strip_prefix("\\X"))
        .or_else(|| raw.strip_prefix("u+"))
        .or_else(|| raw.strip_prefix("U+"))
        .or_else(|| raw.strip_prefix('x'))
        .or_else(|| raw.strip_prefix('X'))?;
    let code = u32::from_str_radix(digits, 16).ok()?;
    char::from_u32(code)
}

/// Splits CSV text into rows of fields under `dialect`.
///
/// The reader is given one character after the other, since it does not say
/// which of them it took for a quote or an escape: that shows in which of them
/// it gives back.
///
/// # Errors
///
/// Returns the reason when the data is malformed (an unterminated quoted
/// field, say), for the caller to surface as a diagnostic.
pub(super) fn parse_csv_rows(
    data: &CsvText,
    dialect: &CsvDialect,
) -> Result<Vec<Vec<CsvField>>, String> {
    let text = data.as_str();
    let written = kept_ranges(text, dialect).into_iter().flat_map(|range| {
        let start = range.start;
        let chars = text[range].char_indices();
        chars.map(move |(offset, char)| (start + offset, char))
    });
    if has_unterminated_quote(written.clone().map(|(_, char)| char), dialect) {
        return Err("unterminated quoted field".to_string());
    }

    // Rows of differing lengths are the caller's business, not an error:
    // docutils pads short rows out to the widest one. A `#` starting a field is
    // ordinary text in RST, not a comment.
    let mut reader = csv_core::ReaderBuilder::new()
        .delimiter(dialect.delimiter)
        .quote(dialect.quote)
        .escape(dialect.escape)
        .double_quote(true)
        .comment(None)
        .build();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = CsvField::default();
    let quote = char::from(dialect.quote);
    let mut output = [0; 2];
    // The character before this one, when it is not in a field.
    let mut swallowed = None;
    for (offset, char) in written {
        let end = offset + char.len_utf8();
        let mut is_kept = false;
        for byte in &text.as_bytes()[offset..end] {
            let mut read = 0;
            while read == 0 {
                let (result, taken, given) =
                    reader.read_field(std::slice::from_ref(byte), &mut output);
                read = taken;
                if given > 0 && !is_kept {
                    is_kept = true;
                    let escape = swallowed.filter(|(at, escape)| {
                        at + 1 == offset
                            && (dialect.escape.map(char::from) == Some(*escape)
                                || (*escape == quote && char == quote))
                    });
                    field.push(char, escape.map_or(offset, |(at, _)| at)..end);
                }
                if let ReadFieldResult::Field { record_end } = result {
                    row.push(std::mem::take(&mut field));
                    if record_end {
                        rows.push(std::mem::take(&mut row));
                    }
                }
            }
        }
        swallowed = (!is_kept).then_some((offset, char));
    }
    // No input is the end of the data, which ends the last row.
    while let (ReadFieldResult::Field { record_end }, ..) = reader.read_field(&[], &mut output) {
        row.push(std::mem::take(&mut field));
        if record_end {
            rows.push(std::mem::take(&mut row));
        }
    }
    Ok(rows)
}

/// Whether the data ends inside a quoted field.
///
/// docutils reads CSV with Python's `strict=True`, which raises on malformed
/// quoting; the `csv` crate has no equivalent setting and instead recovers
/// silently, which would turn a typo into a table quietly swallowing the rest
/// of the document's data. This scan restores a diagnostic for the one
/// malformed case that actually costs the author data — a quote that is never
/// closed. The subtler `strict` complaints (a stray quote *inside* an unquoted
/// field, say) stay permissive, matching the crate.
fn has_unterminated_quote(data: impl Iterator<Item = char>, dialect: &CsvDialect) -> bool {
    let quote = char::from(dialect.quote);
    let escape = dialect.escape.map(char::from);
    let mut in_quotes = false;
    let mut chars = data.peekable();
    while let Some(char) = chars.next() {
        if in_quotes && escape == Some(char) {
            chars.next();
        } else if char == quote {
            // A doubled quote inside a quoted field is an escaped quote, not
            // the field's end.
            if in_quotes && chars.peek() == Some(&quote) {
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        }
    }
    in_quotes
}

/// The ranges of `data` that are read: unless `:keepspace:` is given, without
/// the spaces between the start of a field and what it holds, which Python's
/// `skipinitialspace` leaves out for docutils.
///
/// Done before the data is split, since a quote opens a quoted field only as
/// the field's first character: behind a space, the field would be cut at the
/// first delimiter or line break inside its quotes.
fn kept_ranges(data: &str, dialect: &CsvDialect) -> Vec<Range<usize>> {
    let delimiter = char::from(dialect.delimiter);
    let quote = char::from(dialect.quote);
    let escape = dialect.escape.map(char::from);
    let mut kept = Vec::new();
    let mut from = 0;
    let mut at_start = true;
    let mut quoted = false;
    let mut chars = data.char_indices().peekable();
    while let Some((offset, char)) = chars.next() {
        if at_start && char == ' ' && !dialect.keepspace {
            if from < offset {
                kept.push(from..offset);
            }
            from = offset + 1;
            continue;
        }
        if escape == Some(char) {
            chars.next();
            at_start = false;
        } else if quoted {
            // A doubled quote stands for one and closes nothing.
            if char == quote && chars.next_if(|(_, next)| *next == quote).is_none() {
                quoted = false;
            }
        } else {
            quoted = at_start && char == quote;
            at_start = char == delimiter || char == '\n';
        }
    }
    kept.push(from..data.len());
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedded_text::WrittenPiece;
    use rinx_ast::Domain;

    fn option(name: &str, value: &str) -> OptionLine {
        crate::directives::rst_block::option_line(name, value)
    }

    fn rows(data: &str, dialect: &CsvDialect) -> Vec<Vec<String>> {
        let rows = parse_csv_rows(&CsvText::of_file(data), dialect).expect("well-formed CSV");
        let texts = |row: Vec<CsvField>| row.iter().map(|it| it.as_str().to_string()).collect();
        rows.into_iter().map(texts).collect()
    }

    #[test]
    fn test_default_dialect_is_comma_separated_and_double_quoted() {
        // Given / When
        let dialect = CsvDialect::default();

        // Then
        assert_eq!(dialect.delimiter, b',');
        assert_eq!(dialect.quote, b'"');
        assert_eq!(dialect.escape, None);
        assert!(!dialect.keepspace);
    }

    #[test]
    fn test_read_option_sets_the_delimiter() {
        // Given
        let mut dialect = CsvDialect::default();
        let mut diagnostics = Diagnostics::default();

        // When
        dialect.read_option(
            &CsvDialectOption::Delim,
            &option("delim", ";"),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert!(diagnostics.is_empty());
        assert_eq!(dialect.delimiter, b';');
    }

    #[test]
    fn test_read_option_sets_the_quote_and_escape_characters() {
        // Given
        let mut dialect = CsvDialect::default();
        let mut diagnostics = Diagnostics::default();

        // When
        dialect.read_option(
            &CsvDialectOption::Quote,
            &option("quote", "'"),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );
        dialect.read_option(
            &CsvDialectOption::Escape,
            &option("escape", "\\"),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert!(diagnostics.is_empty());
        assert_eq!(dialect.quote, b'\'');
        assert_eq!(dialect.escape, Some(b'\\'));
    }

    #[test]
    fn test_read_option_treats_keepspace_as_a_flag() {
        // Given
        let mut dialect = CsvDialect::default();
        let mut diagnostics = Diagnostics::default();

        // When
        dialect.read_option(
            &CsvDialectOption::Keepspace,
            &option("keepspace", ""),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert!(dialect.keepspace);
    }

    #[test]
    fn test_parse_single_char_option_accepts_a_literal_character() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let byte = parse_single_char_option(";", "delim", &mut diagnostics, None);

        // Then
        assert_eq!(byte, Some(b';'));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_parse_single_char_option_accepts_the_space_and_tab_keywords() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let space = parse_single_char_option("space", "delim", &mut diagnostics, None);
        let tab = parse_single_char_option("tab", "delim", &mut diagnostics, None);

        // Then
        assert_eq!(space, Some(b' '));
        assert_eq!(tab, Some(b'\t'));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_parse_single_char_option_accepts_every_code_point_spelling() {
        // Given
        let spellings = ["0x20", "0X20", "\\x20", "x20", "u+0020", "U+0020"];
        let mut diagnostics = Diagnostics::default();

        // When / Then
        for spelling in spellings {
            assert_eq!(
                parse_single_char_option(spelling, "delim", &mut diagnostics, None),
                Some(b' '),
                "spelling {spelling} should resolve to a space"
            );
        }
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_parse_single_char_option_rejects_a_multi_character_value() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let byte = parse_single_char_option("::", "delim", &mut diagnostics, None);

        // Then
        assert_eq!(byte, None);
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("single character"),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_parse_single_char_option_rejects_an_empty_value() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let byte = parse_single_char_option("", "quote", &mut diagnostics, None);

        // Then
        assert_eq!(byte, None);
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn test_parse_single_char_option_rejects_a_non_ascii_character() {
        // Given — docutils would accept this; we cannot, see the doc comment.
        let mut diagnostics = Diagnostics::default();

        // When
        let byte = parse_single_char_option("§", "delim", &mut diagnostics, None);

        // Then
        assert_eq!(byte, None);
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("only ASCII"),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_parse_single_char_option_rejects_a_non_ascii_code_point() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let byte = parse_single_char_option("0x00a7", "delim", &mut diagnostics, None);

        // Then
        assert_eq!(byte, None);
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("only ASCII"),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_parse_csv_rows_splits_simple_data() {
        // Given
        let data = "Fruit,Colour\nApple,Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["Fruit", "Colour"], vec!["Apple", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_keeps_a_comma_inside_a_quoted_field() {
        // Given
        let data = "\"Apple, Braeburn\",Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["Apple, Braeburn", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_unescapes_a_doubled_quote() {
        // Given
        let data = "\"He said \"\"hi\"\"\",Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["He said \"hi\"", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_keeps_a_newline_inside_a_quoted_field() {
        // Given
        let data = "\"first\nsecond\",Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["first\nsecond", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_honours_a_custom_delimiter() {
        // Given
        let dialect = CsvDialect {
            delimiter: b';',
            ..CsvDialect::default()
        };

        // When
        let parsed = rows("Apple;Red\n", &dialect);

        // Then
        assert_eq!(parsed, vec![vec!["Apple", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_honours_a_custom_quote_character() {
        // Given
        let dialect = CsvDialect {
            quote: b'\'',
            ..CsvDialect::default()
        };

        // When
        let parsed = rows("'Apple, Braeburn',Red\n", &dialect);

        // Then
        assert_eq!(parsed, vec![vec!["Apple, Braeburn", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_honours_a_custom_escape_character() {
        // Given
        let dialect = CsvDialect {
            escape: Some(b'\\'),
            ..CsvDialect::default()
        };

        // When
        let parsed = rows("\"He said \\\"hi\\\"\",Red\n", &dialect);

        // Then
        assert_eq!(parsed, vec![vec!["He said \"hi\"", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_strips_leading_space_by_default() {
        // Given
        let data = "Apple,   Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["Apple", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_keeps_leading_space_under_keepspace() {
        // Given
        let dialect = CsvDialect {
            keepspace: true,
            ..CsvDialect::default()
        };

        // When
        let parsed = rows("Apple,   Red\n", &dialect);

        // Then
        assert_eq!(parsed, vec![vec!["Apple", "   Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_keeps_trailing_space() {
        // Given — docutils' skipinitialspace never touches trailing space.
        let data = "Apple  ,Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["Apple  ", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_allows_rows_of_differing_lengths() {
        // Given
        let data = "a,b,c\nd,e\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["a", "b", "c"], vec!["d", "e"]]);
    }

    #[test]
    fn test_parse_csv_rows_treats_a_leading_hash_as_data() {
        // Given
        let data = "#hash,Red\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(parsed, vec![vec!["#hash", "Red"]]);
    }

    #[test]
    fn test_parse_csv_rows_reports_an_unterminated_quoted_field() {
        // Given
        let data = "\"unterminated, Red\nApple, Red\n";

        // When
        let result = parse_csv_rows(&CsvText::of_file(data), &CsvDialect::default());

        // Then
        let message = result.expect_err("expected an error for unterminated quoting");
        assert!(message.contains("unterminated"), "{message}");
    }

    #[test]
    fn test_has_unterminated_quote_accepts_balanced_data() {
        // Given / When / Then
        let dialect = CsvDialect::default();
        assert!(!has_unterminated_quote("\"a\",b\n".chars(), &dialect));
        assert!(!has_unterminated_quote("a,b\n".chars(), &dialect));
        assert!(!has_unterminated_quote("\"a\"\"b\"\n".chars(), &dialect));
        assert!(!has_unterminated_quote("\"a\nb\"\n".chars(), &dialect));
    }

    #[test]
    fn test_has_unterminated_quote_detects_an_unclosed_field() {
        // Given / When / Then
        let dialect = CsvDialect::default();
        assert!(has_unterminated_quote("\"a,b\n".chars(), &dialect));
        assert!(has_unterminated_quote("a,\"b\n".chars(), &dialect));
    }

    #[test]
    fn test_has_unterminated_quote_respects_the_escape_character() {
        // Given — the escaped quote must not be read as the field's end.
        let dialect = CsvDialect {
            escape: Some(b'\\'),
            ..CsvDialect::default()
        };

        // When / Then
        assert!(!has_unterminated_quote("\"a\\\"b\"\n".chars(), &dialect));
        assert!(has_unterminated_quote("\"a\\\"b\n".chars(), &dialect));
    }

    #[test]
    fn test_parse_csv_rows_returns_nothing_for_empty_data() {
        // Given
        let data = "";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert!(parsed.is_empty());
    }

    #[test]
    fn test_parse_csv_rows_reads_a_quoted_field_behind_a_space() {
        // Given
        let data = "Quince, \"Cook it,\nthen again.\"\n\"a\"\"b, c\",  \" d\"\n";

        // When
        let parsed = rows(data, &CsvDialect::default());

        // Then
        assert_eq!(
            parsed,
            vec![
                vec!["Quince", "Cook it,\nthen again."],
                vec!["a\"b, c", " d"]
            ]
        );
    }

    #[test]
    fn test_kept_ranges_have_every_other_space() {
        // Given
        let dialect = CsvDialect {
            escape: Some(b'\\'),
            ..CsvDialect::default()
        };
        let data = "  a b ,  \"x,  y\" ,  \\\"z\n  c";

        // When
        let kept = kept_ranges(data, &dialect);

        // Then
        let kept: String = kept.into_iter().map(|range| &data[range]).collect();
        assert_eq!(kept, "a b ,\"x,  y\" ,\\\"z\nc");
    }

    #[test]
    fn test_parse_csv_rows_knows_where_each_character_is_written() {
        // Given fields with a doubled quote, behind spaces and over two lines
        let data = CsvText::of_file("é,  \"b\"\"c\"\n\"d\ne\",\"\\\"f\"");
        let dialect = CsvDialect {
            escape: Some(b'\\'),
            ..CsvDialect::default()
        };

        // When
        let rows = parse_csv_rows(&data, &dialect).expect("well-formed CSV");

        // Then
        let written = |row: usize, column: usize| {
            let lines = rows[row][column].written_lines(&data);
            let place =
                |piece: &WrittenPiece| (piece.column, piece.written_line, piece.written_column);
            lines
                .iter()
                .map(|line| line.iter().map(place).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        assert_eq!(rows[0][1].as_str(), "b\"c");
        assert_eq!(rows[1][1].as_str(), "\"f");
        assert_eq!(written(0, 0), [[(0, 0, 0)]]);
        assert_eq!(written(0, 1), [[(0, 0, 5), (2, 0, 8)]]);
        assert_eq!(written(1, 0), [[(0, 1, 1)], [(0, 2, 0)]]);
        assert_eq!(written(1, 1), [[(0, 2, 4), (1, 2, 6)]]);
    }

    #[test]
    fn test_parse_csv_rows_keeps_characters_of_several_bytes_whole() {
        // Given
        let dialect = CsvDialect {
            escape: Some(b'^'),
            ..CsvDialect::default()
        };
        for (text, says, pieces) in [
            ("\"^é\"", "é", &[(0, 1), (1, 3)][..]),
            ("\"^é^é x\"", "éé x", &[(0, 1), (1, 3), (2, 5)]),
            ("\"a^😀 b\"", "a😀 b", &[(0, 1), (2, 4)]),
            ("é^é", "é^é", &[(0, 0)]),
        ] {
            // When
            let data = CsvText::of_file(text);
            let rows = parse_csv_rows(&data, &dialect).expect("well-formed CSV");

            // Then
            let lines = rows[0][0].written_lines(&data);
            let written: Vec<_> = lines[0]
                .iter()
                .map(|piece| (piece.column, piece.written_column))
                .collect();
            assert_eq!(rows[0][0].as_str(), says);
            assert_eq!(written, pieces, "{text}");
        }
    }
}
