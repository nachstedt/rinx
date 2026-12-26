//! Code between backticks.

use std::collections::BTreeMap;

use super::state::{State, TokenKind};

/// Where the runs of backticks of each length start, in the order written.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct BacktickRuns(BTreeMap<usize, Vec<usize>>);

impl BacktickRuns {
    /// The runs in `source`, whatever stands around them.
    fn new(source: &str) -> Self {
        let mut runs = Self::default();
        let mut at = 0;
        while let Some(found) = source[at..].find('`') {
            let start = at + found;
            let length = run_length(&source[start..]);
            runs.0.entry(length).or_default().push(start);
            at = start + length;
        }
        runs
    }

    /// The start of the first run of `length` from byte `at` on.
    fn next(&self, length: usize, at: usize) -> Option<usize> {
        let starts = self.0.get(&length)?;
        let index = starts.partition_point(|&start| start < at);
        starts.get(index).copied()
    }
}

/// How many backticks `text` starts with.
fn run_length(text: &str) -> usize {
    text.bytes().take_while(|&byte| byte == b'`').count()
}

/// Reads the code that the backticks at `state.at` start. They are text when
/// as many do not follow.
pub(super) fn read(state: &mut State) {
    let marker = run_length(state.rest());
    let source = state.source;
    let content = state.at + marker;
    let runs = state
        .backtick_runs
        .get_or_insert_with(|| BacktickRuns::new(source));
    match runs.next(marker, content) {
        Some(end) => {
            state.push(end + marker - state.at, TokenKind::Code(marker));
        }
        None => state.push_text(marker),
    }
}

/// The text of the code `written` with `marker` backticks on either side.
pub(super) fn content(written: &str, marker: usize) -> String {
    let content = written[marker..written.len() - marker].replace('\n', " ");
    let inner = content
        .strip_prefix(' ')
        .and_then(|content| content.strip_suffix(' '));
    match inner {
        Some(inner) if inner.contains(|character| character != ' ') => inner.to_string(),
        _ => content,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::read as outline;

    #[test]
    fn test_read_looks_for_a_run_of_the_same_length() {
        // Given / When / Then
        assert_eq!(outline("`a``b` c"), "{code a``b} c");
        assert_eq!(outline("``a` `b`"), "``a{code  }b`");
        assert_eq!(outline("`a"), "`a");
        assert_eq!(outline(r"`a\`b"), r"{code a\}b");
        assert_eq!(outline(r"\``a`"), r"{\`}{code a}");
        assert_eq!(outline(r"`` \``a`"), r"{code  \}a`");
    }

    #[test]
    fn test_new_finds_every_run() {
        // Given / When
        let runs = BacktickRuns::new("`a``é`");

        // Then
        assert_eq!(runs.0, BTreeMap::from([(1, vec![0, 6]), (2, vec![2])]));
        assert_eq!((runs.next(1, 0), runs.next(1, 1)), (Some(0), Some(6)));
        assert_eq!((runs.next(1, 7), runs.next(3, 0)), (None, None));
    }

    #[test]
    fn test_run_length_counts_backticks_at_the_start() {
        // Given / When / Then
        assert_eq!(run_length("``a`"), 2);
        assert_eq!(run_length("a`"), 0);
    }

    #[test]
    fn test_content_takes_one_space_off_either_side() {
        // Given
        let cases = [
            ("` a `", "a"),
            ("`  a  `", " a "),
            ("` a`", " a"),
            ("`  `", "  "),
            ("` `", " "),
            ("`\na\nb\n`", "a b"),
        ];

        for (written, expected) in cases {
            // When / Then
            assert_eq!(content(written, 1), expected, "{written:?}");
        }
        assert_eq!(content("``a`b``", 2), "a`b");
    }
}
