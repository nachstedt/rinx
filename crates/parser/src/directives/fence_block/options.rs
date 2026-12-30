//! The options at the start of a directive's fence, in either form: lines
//! `:name: value`, or a block between two `---` (MyST-Parser's
//! `_parse_directive_options`).

use super::reader::FenceLine;
use super::yaml::{YamlLine, YamlOption, read_options};
use crate::directives::options::{OptionLine, ValueLine};
use crate::indent::strip_indent;

/// What the options at the start of a fence's content take up.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct OptionBlock {
    /// The first line behind them.
    pub(super) end: usize,
    pub(super) form: OptionForm,
}

/// How a fence's options are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionForm {
    /// `:name: value`, YAML behind the first colon.
    Colons,
    /// YAML between two lines of `---`.
    Dashes {
        /// The line of the second, or that behind the last when there is none.
        closing: usize,
    },
}

/// Finds the options in `lines`, a directive's block, whose line 0 is the text
/// behind its name.
///
/// Text behind the closing `---` is the first line of the content, so that is
/// taken off its line here.
pub(super) fn find_options(lines: &mut [FenceLine]) -> OptionBlock {
    let opens = |line: &FenceLine| line.text.starts_with("---");
    if lines.get(1).is_some_and(opens) {
        let found = (2..lines.len()).find(|&index| opens(&lines[index]));
        let closing = found.unwrap_or(lines.len());
        let has_text = lines.get_mut(closing).is_some_and(cut_dashes);
        let end = if has_text {
            closing
        } else {
            lines.len().min(closing + 1)
        };
        return OptionBlock {
            end,
            form: OptionForm::Dashes { closing },
        };
    }
    let below = lines.iter().skip(1);
    OptionBlock {
        end: 1 + below.take_while(|line| is_option_line(&line.text)).count(),
        form: OptionForm::Colons,
    }
}

/// The names and values of the options that `text`, the content of a directive's
/// fence, starts with, and what is behind them. Options that cannot be read are
/// a part of that.
pub(in crate::directives) fn split_fence_options(text: &str) -> (Vec<(String, String)>, String) {
    let below = text.lines().map(ToString::to_string);
    let mut lines: Vec<FenceLine> = std::iter::once(String::new())
        .chain(below)
        .map(FenceLine::new)
        .collect();
    let found = find_options(&mut lines);
    let Ok(read) = read_options(&found.yaml_lines(&lines)) else {
        return (Vec::new(), text.to_string());
    };
    let options = read.options.into_iter().map(|option| {
        let option = found.option_line(option, &lines);
        (option.name, option.value)
    });
    let content: Vec<&str> = lines[found.end..]
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    (options.collect(), content.join("\n"))
}

/// Takes the dashes and one space off the closing `line`, saying whether
/// any text is left.
fn cut_dashes(line: &mut FenceLine) -> bool {
    let rest = line.text.trim_start_matches('-');
    let rest = rest.strip_prefix(' ').unwrap_or(rest).to_string();
    // Dashes and a space, so bytes are characters.
    line.cut += line.text.len() - rest.len();
    line.text = rest;
    !line.text.is_empty()
}

/// The characters `textwrap.dedent` takes off each of `lines`: the blanks that
/// all but the empty ones start with. A tab and a space differ, however wide.
fn shared_margin(lines: &[&str]) -> usize {
    let mut blanks = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]);
    let Some(first) = blanks.next() else {
        return 0;
    };
    // Blanks and tabs, so bytes are characters.
    blanks.fold(first.len(), |shared, other| {
        let both = first[..shared].bytes().zip(other.bytes());
        both.take_while(|(one, other)| one == other).count()
    })
}

/// `is_option_line`: whether `line` starts with a colon, but with no fence of
/// three.
fn is_option_line(line: &str) -> bool {
    let written = line.trim_start();
    written.starts_with(':') && !written.starts_with(":::")
}

impl OptionBlock {
    /// The lines of `lines` its options stand on, without what makes them
    /// options.
    pub(super) fn yaml_lines<'l>(&self, lines: &'l [FenceLine]) -> Vec<YamlLine<'l>> {
        match self.form {
            OptionForm::Colons => (1..self.end)
                .map(|line_index| {
                    let line = lines[line_index].text.as_str();
                    let written = line.trim_start();
                    let blanks = &line[..line.len() - written.len()];
                    YamlLine {
                        text: written.strip_prefix(':').unwrap_or(written),
                        line_index,
                        column: blanks.chars().count() + 1,
                    }
                })
                .collect(),
            OptionForm::Dashes { closing } => {
                let written: Vec<&str> = lines[2.min(closing)..closing]
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect();
                let indent = shared_margin(&written);
                (2..)
                    .zip(written)
                    .map(|(line_index, line)| YamlLine {
                        text: strip_indent(line, indent),
                        line_index,
                        column: indent,
                    })
                    .collect()
            }
        }
    }

    /// `option` as every reader hands one over, written on `lines`.
    pub(super) fn option_line(&self, option: YamlOption, lines: &[FenceLine]) -> OptionLine {
        let (line_index, key_column) = option.start;
        // The colon before the name is part of it, as the one behind it is.
        let start = match self.form {
            OptionForm::Colons => key_column.saturating_sub(1),
            OptionForm::Dashes { .. } => key_column,
        };
        let name_end = match option.key_end {
            (line, column) if line == line_index => column,
            _ => lines[line_index].text.chars().count(),
        };
        let value_lines = value_lines(option.value, option.key_end);
        let value = joined_by_spaces(value_lines.iter().map(|line| line.text.as_str()));
        OptionLine {
            name: option.key,
            value,
            raw: written_text(lines, (line_index, start), option.end),
            line_index,
            name_columns: start..name_end,
            value_lines,
            end: option.end,
        }
    }
}

/// `lines` of a YAML value in the shape every reader gives one: a value of one
/// line as if it stood beside the name, and any other below it.
///
/// Blank lines at the end are left out, which no value has in reStructuredText.
fn value_lines(mut lines: Vec<ValueLine>, key_end: (usize, usize)) -> Vec<ValueLine> {
    while lines.last().is_some_and(|line| line.text.trim().is_empty()) {
        lines.pop();
    }
    if let [only] = &mut lines[..] {
        trim_line(only);
        return lines;
    }
    let beside = ValueLine {
        text: String::new(),
        line_index: key_end.0,
        column: key_end.1,
        jumps: Vec::new(),
    };
    lines.insert(0, beside);
    lines
}

/// Takes the blanks around the text of `line` off it, when it was written in
/// one piece.
fn trim_line(line: &mut ValueLine) {
    if line.jumps.is_empty() {
        let text = line.text.trim_start();
        line.column += line.text[..line.text.len() - text.len()].chars().count();
        line.text = text.trim_end().to_string();
    }
}

/// `parts` without the blanks around each, a space between each two.
fn joined_by_spaces<'t>(parts: impl Iterator<Item = &'t str>) -> String {
    let written: Vec<&str> = parts
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    written.join(" ")
}

/// What `lines` hold from `start` up to `end`, as one line.
fn written_text(lines: &[FenceLine], start: (usize, usize), end: (usize, usize)) -> String {
    let parts = (start.0..=end.0).filter_map(|index| {
        let line = lines.get(index)?.text.as_str();
        let to = if index == end.0 { end.1 } else { usize::MAX };
        let from = if index == start.0 { start.1 } else { 0 };
        let kept = &line[..line.len() - strip_indent(line, to).len()];
        Some(strip_indent(kept, from))
    });
    joined_by_spaces(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with `written` below an empty opening line.
    fn block(written: &[&str]) -> Vec<FenceLine> {
        std::iter::once(&"")
            .chain(written)
            .map(|text| FenceLine::new((*text).to_string()))
            .collect()
    }

    /// The options of `written`, and the first line behind them.
    fn read(written: &[&str]) -> (Vec<OptionLine>, usize) {
        let mut lines = block(written);
        let found = find_options(&mut lines);
        let options = read_options(&found.yaml_lines(&lines)).unwrap().options;
        let options = options
            .into_iter()
            .map(|option| found.option_line(option, &lines))
            .collect();
        (options, found.end)
    }

    #[test]
    fn test_split_fence_options_reads_either_form() {
        for (text, options, content) in [
            (":a: 'b'\n:c:\nd\ne", &[("a", "b"), ("c", "")][..], "d\ne"),
            ("---\na: b\n---\nd", &[("a", "b")], "d"),
            (":a: 'b\nc", &[], ":a: 'b\nc"),
            ("a", &[], "a"),
            ("", &[], ""),
        ] {
            // Given / When
            let (found, rest) = split_fence_options(text);

            // Then
            let found: Vec<_> = found
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            assert_eq!((&found[..], rest.as_str()), (options, content), "{text}");
        }
    }

    #[test]
    fn test_find_options_takes_the_lines_with_a_colon() {
        for (written, end) in [
            (&[][..], 1),
            (&["text"], 1),
            (&[":a: b", "  :c:", "text"], 3),
            (&[":a: b", "", ":c: d"], 2),
            // A nested directive of the `colon_fence` extension.
            (&[":::{note}"], 1),
            (&["", ":a: b"], 1),
        ] {
            // Given / When
            let found = find_options(&mut block(written));

            // Then
            assert_eq!(
                (found.end, found.form),
                (end, OptionForm::Colons),
                "{written:?}"
            );
        }
    }

    #[test]
    fn test_find_options_takes_a_block_between_dashes() {
        for (written, end, closing) in [
            (&["---", "a: b", "---", "text"][..], 4, 3),
            (&["---", "---"], 3, 2),
            (&["----", "a: b", "-----"], 4, 3),
            (&["---", "a: b"], 3, 3),
            (&["---"], 2, 2),
            (&["---", "a: b", "--- text"], 3, 3),
        ] {
            // Given / When
            let found = find_options(&mut block(written));

            // Then
            assert_eq!(
                (found.end, found.form),
                (end, OptionForm::Dashes { closing }),
                "{written:?}"
            );
        }
    }

    #[test]
    fn test_find_options_leaves_the_text_behind_the_dashes() {
        // Given
        let mut lines = block(&["---", "---  text"]);

        // When
        find_options(&mut lines);

        // Then
        assert_eq!((lines[2].text.as_str(), lines[2].cut), (" text", 4));
    }

    #[test]
    fn test_options_are_read_and_placed_in_either_form() {
        // Given / When
        let (colons, _) = read(&["  :name: a b"]);
        let (dashes, _) = read(&["---", "  name: a b", "  x:", "---"]);

        // Then
        assert_eq!(
            (colons[0].name.as_str(), colons[0].value.as_str()),
            ("name", "a b")
        );
        assert_eq!(
            (colons[0].raw.as_str(), colons[0].name_columns.clone()),
            (":name: a b", 2..8)
        );
        assert_eq!(
            (colons[0].line_index, colons[0].value_start(), colons[0].end),
            (1, Some((1, 9)), (1, 12))
        );
        assert_eq!(
            (dashes[0].raw.as_str(), dashes[0].name_columns.clone()),
            ("name: a b", 2..7)
        );
        assert_eq!(
            (dashes[0].line_index, dashes[0].value_start()),
            (2, Some((2, 8)))
        );
        assert_eq!((dashes[1].value.as_str(), dashes[1].end), ("", (3, 4)));
    }

    #[test]
    fn test_a_value_keeps_its_lines() {
        // Given / When
        let (options, _) = read(&[
            "---",
            "a: |",
            "  x",
            "    y",
            "",
            "b: '  z '",
            "c: >",
            "  x",
            "  y",
            "---",
        ]);

        // Then
        assert_eq!(
            (
                options[0].value.as_str(),
                options[0].multiline_value().as_str()
            ),
            ("x y", "x\n  y")
        );
        assert_eq!(options[0].raw, "a: | x y");
        assert_eq!(
            (options[1].value.as_str(), options[1].value_start()),
            ("z", Some((6, 6)))
        );
        assert_eq!(
            (options[2].value.as_str(), options[2].value_start()),
            ("x y", None)
        );
    }

    #[test]
    fn test_written_text_joins_the_lines_of_an_option() {
        // Given
        let lines = block(&["ab: c d", "  e f"]);

        // When / Then
        assert_eq!(written_text(&lines, (1, 0), (2, 3)), "ab: c d e");
        assert_eq!(written_text(&lines, (1, 4), (1, 5)), "c");
    }

    #[test]
    fn test_shared_margin_tells_a_tab_from_spaces() {
        // Given / When / Then
        for (lines, margin) in [
            (&["  a", "", "    b"][..], 2),
            (&["\ta", "\t b"], 1),
            (&["\ta", " b"], 0),
            (&[" \ta", "  b"], 1),
            (&["", " "], 0),
            (&[], 0),
        ] {
            assert_eq!(shared_margin(lines), margin, "{lines:?}");
        }
    }

    #[test]
    fn test_a_block_indented_by_tabs_and_spaces_is_refused() {
        // Given a value whose text is indented by spaces, its name by a tab
        let mut lines = block(&["---", "\talt: >", "  a", "---"]);
        let found = find_options(&mut lines);

        // When / Then
        assert!(read_options(&found.yaml_lines(&lines)).is_err());
    }

    #[test]
    fn test_is_option_line_leaves_a_colon_fence_alone() {
        // Given / When / Then
        assert!(is_option_line(" :a") && is_option_line("::"));
        assert!(!is_option_line(":::") && !is_option_line("a:"));
    }
}
