//! The `:name: value` lines a directive's options are written as in
//! reStructuredText: splitting them off a block and saying where each name and
//! value stands, without judging what they mean — `super::super::options` does.

use crate::blocks::field_marker::split_field_marker;
use crate::directives::options::{OptionLine, ValueLine};

/// Splits the leading `:option:` lines off an already-unindented directive
/// body, returning them plus the index of the first line that isn't an option
/// (where the real body content starts). The option block is the run of lines
/// directly below the directive and ends at the first blank line.
///
/// A line whose closing colon is missing (`:oops`) is still returned, with the
/// whole remainder as its `name`, so that it reaches the caller's
/// unknown-option diagnostic rather than being silently swallowed as body.
///
/// An option's value may run over several lines: docutils parses a directive's
/// option block as a *field list*, and a field body continues on any following
/// line indented past the field marker. Since these lines arrive already
/// unindented, an option starts at column 0 and a continuation is simply a
/// line that is indented at all. Continuations are joined with a single space
/// — [`OptionLine::multiline_value`] keeps them apart — which is what a field
/// body's text does when it is normalized — `CPython`'s
/// `pathlib.rst` wraps one `:alt:` across five lines, and without this the
/// last four would be read as directive content.
pub(in crate::directives) fn scan_option_lines(
    unindented_lines: &[String],
) -> (Vec<OptionLine>, usize) {
    let mut options: Vec<OptionLine> = Vec::new();
    let mut index = 0;
    while index < unindented_lines.len() {
        let raw_line = &unindented_lines[index];
        let line = raw_line.trim();
        // A blank line ends the option block for good: docutils reads options
        // only from the lines directly below the directive, so everything
        // after one is content — indented text (how a `.. code-block::
        // :dedent:` writes its first line) and `:role:`-looking lines (how a
        // code block showing roles writes its) alike.
        if line.is_empty() {
            while unindented_lines
                .get(index)
                .is_some_and(|blank| blank.trim().is_empty())
            {
                index += 1;
            }
            break;
        }
        // An indented line continues the option above it; with no option
        // above it, it is body content and the option block is over.
        if raw_line.starts_with(char::is_whitespace) {
            let Some(previous) = options.last_mut() else {
                break;
            };
            if !previous.value.is_empty() {
                previous.value.push(' ');
            }
            previous.value.push_str(line);
            previous.raw.push(' ');
            previous.raw.push_str(line);
            previous.value_lines.push(ValueLine {
                text: raw_line.trim_end().to_string(),
                line_index: index,
                column: 0,
                jumps: Vec::new(),
            });
            previous.end = (index, raw_line.trim_end().chars().count());
            index += 1;
            continue;
        }
        let Some(rest) = line.strip_prefix(':') else {
            break;
        };
        // A name may hold colons no blank follows (`:a:b: value`). One no
        // blank follows at all is still read, up to its first.
        let (name, value) = match split_field_marker(line).or_else(|| rest.split_once(':')) {
            Some((name, value)) => (name, value.trim()),
            None => (rest, ""),
        };
        let length = line.chars().count();
        options.push(OptionLine {
            name: name.to_string(),
            value: value.to_string(),
            raw: line.to_string(),
            line_index: index,
            // Up to the end of the line without a closing colon.
            name_columns: 0..(name.chars().count() + "::".len()).min(length),
            value_lines: vec![ValueLine {
                text: value.to_string(),
                line_index: index,
                // The value ends the line.
                column: length - value.chars().count(),
                jumps: Vec::new(),
            }],
            end: (index, length),
        });
        index += 1;
    }
    (options, index)
}

/// The names and values of the options that `text`, all below the name of a
/// directive nothing is known about, starts with, and what is behind them.
pub(in crate::directives) fn split_field_options(text: &str) -> (Vec<(String, String)>, String) {
    let lines: Vec<String> = text.lines().map(ToString::to_string).collect();
    if !lines.first().is_some_and(|line| is_field_marker(line)) {
        return (Vec::new(), text.to_string());
    }
    let (options, end) = scan_option_lines(&lines);
    let options = options.into_iter().map(|it| (it.name, it.value));
    (options.collect(), lines[end..].join("\n"))
}

/// Whether `line` opens with a field marker — `:name:` followed by whitespace
/// or the end of the line — by docutils' own `field_marker` pattern.
///
/// Stricter than [`scan_option_lines`]' leading-colon test, and needed where
/// content and options can share a block: `:pep:`634` -- text` starts with a
/// colon, but the backtick after the second one makes it a role, not a field.
pub(in crate::directives) fn is_field_marker(line: &str) -> bool {
    let Some(rest) = line.strip_prefix(':') else {
        return false;
    };
    let mut chars = rest.chars().peekable();
    if matches!(chars.peek(), None | Some(':' | ' ')) {
        return false;
    }
    let mut previous = ' ';
    while let Some(current) = chars.next() {
        match current {
            '\\' => {
                // An escaped character is part of the name, whatever it is.
                chars.next();
            }
            ':' => match chars.peek() {
                None | Some(' ' | '\t') => return previous != ' ',
                Some('`') => return false,
                Some(_) => {}
            },
            _ => {}
        }
        previous = current;
    }
    false
}

/// A test's option `name` with `value`, written on a line of its own.
#[cfg(test)]
pub(in crate::directives) fn option_line(name: &str, value: &str) -> OptionLine {
    let (mut options, _) = scan_option_lines(&[format!(":{name}: {value}")]);
    options.pop().expect("an option line")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn test_split_field_options_ends_with_the_block_of_options() {
        for (text, options, content) in [
            (
                ":a: b\n  c\n:d:\n\ne\n  f",
                &[("a", "b c"), ("d", "")][..],
                "e\n  f",
            ),
            (":a: b", &[("a", "b")], ""),
            (":a:`b` c", &[], ":a:`b` c"),
            ("", &[], ""),
        ] {
            // Given / When
            let (found, rest) = split_field_options(text);

            // Then
            let found: Vec<_> = found
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            assert_eq!((&found[..], rest.as_str()), (options, content), "{text}");
        }
    }

    #[test]
    fn test_scan_option_lines_splits_name_and_value() {
        // Given
        let body = lines(&[":header-rows: 1", ":widths: 30 70", "", "* - Cell"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].name, "header-rows");
        assert_eq!(options[0].value, "1");
        assert_eq!(options[1].name, "widths");
        assert_eq!(options[1].value, "30 70");
        assert_eq!(body_start, 3);
    }

    #[test]
    fn test_scan_option_lines_keeps_the_lines_of_a_value_continued_below() {
        // When
        let (options, _) = scan_option_lines(&lines(&[":alt: one", "   two", ":name: x"]));

        // Then
        let line = |text: &str, line_index, column| ValueLine {
            text: text.to_string(),
            line_index,
            column,
            jumps: Vec::new(),
        };
        assert_eq!(
            options[0].value_lines,
            [line("one", 0, 6), line("   two", 1, 0)]
        );
        assert_eq!(options[1].value_lines, [line("x", 2, 7)]);
    }

    #[test]
    fn test_scan_option_lines_accepts_a_value_with_no_space_after_the_colon() {
        // Given
        let body = lines(&[":header-rows:1"]);

        // When
        let (options, _) = scan_option_lines(&body);

        // Then
        assert_eq!(options[0].name, "header-rows");
        assert_eq!(options[0].value, "1");
    }

    #[test]
    fn test_scan_option_lines_treats_a_flag_option_as_an_empty_value() {
        // Given
        let body = lines(&[":keepspace:"]);

        // When
        let (options, _) = scan_option_lines(&body);

        // Then
        assert_eq!(options[0].name, "keepspace");
        assert_eq!(options[0].value, "");
    }

    #[test]
    fn test_scan_option_lines_keeps_an_unterminated_option_line() {
        // Given
        let body = lines(&[":oops"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].name, "oops");
        assert_eq!(options[0].raw, ":oops");
        assert_eq!(body_start, 1);
    }

    #[test]
    fn test_scan_option_lines_stops_at_the_first_body_line() {
        // Given
        let body = lines(&[":widths: auto", "Apple, Red", ":not-an-option: x"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 1);
        assert_eq!(body_start, 1);
    }

    #[test]
    fn test_scan_option_lines_joins_a_wrapped_value() {
        // Given — CPython's `pathlib.rst` writes an `:alt:` this way
        let body = lines(&[
            ":alt: Inheritance diagram showing",
            "      the pathlib classes",
        ]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 1);
        assert_eq!(
            options[0].value,
            "Inheritance diagram showing the pathlib classes"
        );
        assert_eq!(body_start, 2);
    }

    #[test]
    fn test_scan_option_lines_joins_a_value_wrapped_over_several_lines() {
        // Given
        let body = lines(&[":alt: one", "      two", "      three"]);

        // When
        let (options, _) = scan_option_lines(&body);

        // Then
        assert_eq!(options[0].value, "one two three");
    }

    #[test]
    fn test_scan_option_lines_continues_a_value_that_started_empty() {
        // Given — the whole value written on the wrapped line
        let body = lines(&[":alt:", "      the only text"]);

        // When
        let (options, _) = scan_option_lines(&body);

        // Then — no leading space from joining onto nothing
        assert_eq!(options[0].value, "the only text");
    }

    #[test]
    fn test_scan_option_lines_ends_the_option_block_at_a_blank_line() {
        // Given — a blank line ends the field body, so the indented line below
        // it is directive content (a `.. code-block:: :dedent:` writes this)
        let body = lines(&[":dedent: 2", "", "     x = 1"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].value, "2");
        assert_eq!(body_start, 2);
    }

    #[test]
    fn test_scan_option_lines_reads_no_option_after_the_blank_line_opening_the_content() {
        // Given — docutils reads options only from the lines directly below
        // the directive, so after a blank line a `:role:`-looking line is
        // content: a code block showing roles writes exactly this
        let body = lines(&["", ":ref:`label`", ":term:`word`"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert!(options.is_empty());
        assert_eq!(body_start, 1);
    }

    #[test]
    fn test_scan_option_lines_reads_no_option_after_the_blank_line_ending_the_options() {
        // Given
        let body = lines(&[":caption: Roles", "", ":ref:`label`"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].name, "caption");
        assert_eq!(body_start, 2);
    }

    #[test]
    fn test_scan_option_lines_stops_at_an_indented_line_with_no_option_above_it() {
        // Given
        let body = lines(&["   indented body content"]);

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert!(options.is_empty());
        assert_eq!(body_start, 0);
    }

    #[test]
    fn test_scan_option_lines_quotes_the_whole_wrapped_line_in_raw() {
        // Given — `raw` is what an unknown-option diagnostic echoes back
        let body = lines(&[":bogus: one", "      two"]);

        // When
        let (options, _) = scan_option_lines(&body);

        // Then
        assert_eq!(options[0].raw, ":bogus: one two");
    }

    #[test]
    fn test_scan_option_lines_returns_nothing_for_an_empty_body() {
        // Given
        let body: Vec<String> = Vec::new();

        // When
        let (options, body_start) = scan_option_lines(&body);

        // Then
        assert!(options.is_empty());
        assert_eq!(body_start, 0);
    }

    #[test]
    fn test_scan_option_lines_reads_a_name_as_docutils_field_marker_does() {
        // Given — a colon within the name, and a marker no blank ends
        let body = [":a:b: c".to_string(), ":class:x".to_string()];

        // When
        let (options, _) = scan_option_lines(&body);

        // Then
        let read: Vec<_> = options
            .iter()
            .map(|option| (option.name.as_str(), option.value.as_str()))
            .collect();
        assert_eq!(read, [("a:b", "c"), ("class", "x")]);
    }

    #[test]
    fn test_is_field_marker_accepts_an_option() {
        // Given / When / Then
        assert!(is_field_marker(":collapsible:"));
        assert!(is_field_marker(":collapsible: open"));
        assert!(is_field_marker(":class: a b"));
    }

    #[test]
    fn test_is_field_marker_refuses_a_role() {
        // Given / When / Then
        assert!(!is_field_marker(
            ":pep:`634` -- Structural Pattern Matching"
        ));
        assert!(!is_field_marker(":ref:`label`"));
    }

    #[test]
    fn test_is_field_marker_refuses_text_and_malformed_markers() {
        // Given / When / Then
        assert!(!is_field_marker("Plain text"));
        assert!(!is_field_marker(":: x"));
        assert!(!is_field_marker(": x:"));
        assert!(!is_field_marker(":name :"));
        assert!(!is_field_marker(":unclosed"));
    }

    #[test]
    fn test_is_field_marker_accepts_an_escaped_colon_in_the_name() {
        // Given / When / Then
        assert!(is_field_marker(r":a\:b: value"));
    }

    #[test]
    fn test_scan_option_lines_places_each_name_and_value() {
        for (line, name_columns, column) in [
            (":é:  a", 0..3, 5),
            (":class:x", 0..7, 7),
            (":flag:", 0..6, 6),
            (":oops", 0..5, 5),
        ] {
            // Given / When
            let (options, _) = scan_option_lines(&lines(&[line]));

            // Then
            assert_eq!(options[0].name_columns, name_columns, "{line}");
            assert_eq!(options[0].value_start(), Some((0, column)), "{line}");
        }
    }

    #[test]
    fn test_option_line_reads_as_written() {
        // Given / When
        let option = option_line("widths", "1 2");

        // Then
        assert_eq!(
            (option.name.as_str(), option.value.as_str()),
            ("widths", "1 2")
        );
        assert_eq!(option.raw, ":widths: 1 2");
    }
}
