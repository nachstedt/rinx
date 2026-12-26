//! Math in an environment of LaTeX, `\begin{align}`, without any other marker
//! (`amsmath_block` of the plugin `amsmath`).

use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::text::Text;
use crate::tree::{BlockKind, Environment};

/// The environments that are math. Each may have a `*` behind its name.
const ENVIRONMENTS: [&str; 13] = [
    "equation", "multline", "gather", "align", "alignat", "flalign", "matrix", "pmatrix",
    "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "eqnarray",
];

/// Reads the environment that `start` opens. A blank line does not end it, and
/// one that is never closed is none.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    let (name, last) = extent(state, start, end)?;
    let indent = state.marks(start).indent.unwrap_or_default();
    let lines = state.unindented_lines(start, last + 1, indent);
    state.line = last + 1;
    Some(BlockKind::Environment(Environment {
        content: Text::new(lines),
        is_numbered: !name.ends_with('*'),
    }))
}

/// Whether an environment is on `line` and those below.
pub(super) fn starts(state: &State, line: usize) -> bool {
    extent(state, line, state.line_end).is_some()
}

/// The name of the environment that starts on `line`, and its last line, which
/// is before `end`: the first that a closing of the same name ends, whatever
/// stands in between.
fn extent<'a>(state: &State<'a>, line: usize, end: usize) -> Option<(&'a str, usize)> {
    if state.is_code(line) || state.is_outdented(line) {
        return None;
    }
    let name = opened(state.content(line))?;
    let last = state.environment_ending(name, line, end)?;
    Some((name, last))
}

/// The name of the environment that `line` starts with.
fn opened(line: &str) -> Option<&str> {
    let (name, _) = line.strip_prefix(r"\begin{")?.split_once('}')?;
    Some(name).filter(|name| is_known(name))
}

/// The name of the environment that `line` ends with the closing of.
pub(super) fn closed(line: &str) -> Option<&str> {
    let line = line.trim_end_matches(is_stripped_by_python);
    let (_, name) = line.strip_suffix('}')?.rsplit_once(r"\end{")?;
    Some(name).filter(|name| is_known(name))
}

/// Whether `name` is that of an environment, with its `*` if it has one.
fn is_known(name: &str) -> bool {
    ENVIRONMENTS.contains(&name.strip_suffix('*').unwrap_or(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline_with, state};
    use crate::options::{Feature, Options, Syntax};

    /// The outline of `text` read with environments.
    fn environments(text: &str) -> Vec<String> {
        outline_with(text, Syntax::MYST.with(Feature::AmsMath))
    }

    #[test]
    fn test_read_takes_all_up_to_the_closing_of_the_same_name() {
        // Given
        let cases = [
            "\\begin{align}a\\end{align}",
            "\\begin{align}\na\n\n  b\n\\end{align} \u{a0}",
            "\\begin{align}\\begin{align*}\n\\end{align*}\nc\\end{align}",
            "\\begin{matrix} % \\end{matrix} a\n$$\n\\end{matrix}",
        ];

        for text in cases {
            // When
            let outline = environments(text);

            // Then
            let lines = text.lines().count();
            assert_eq!(outline, [format!("amsmath numbered 0-{lines} {text:?}")]);
        }
        let starred = environments("\\begin{gather*}\n\\end{gather*}");
        assert_eq!(
            starred,
            ["amsmath 0-2 \"\\\\begin{gather*}\\n\\\\end{gather*}\""]
        );
    }

    #[test]
    fn test_read_ends_at_the_first_closing_of_a_nested_one() {
        // Given
        let text = "\\begin{align}\n\\begin{align}\n\\end{align}\n\\end{align}";

        // When
        let outline = environments(text);

        // Then
        let kinds: Vec<_> = outline.iter().map(|line| line.split(' ').next()).collect();
        assert_eq!(kinds, [Some("amsmath"), Some("paragraph")]);
    }

    #[test]
    fn test_read_leaves_the_rest_to_paragraphs() {
        // Given
        let texts = [
            "\\begin{align}",
            "\\begin{align}\n\\end{align*}",
            "\\begin{align}\n\\end{align} a",
            "\\begin{split}\n\\end{split}",
            "\\begin{align**}\n\\end{align**}",
            "\\begin {align}\n\\end{align}",
            "a \\begin{align}\n\\end{align}",
        ];

        for text in texts {
            // When / Then
            let expected = format!("paragraph 0-{} {text:?}", text.lines().count());
            assert_eq!(environments(text), [expected]);
        }
        let code = environments("    \\begin{align}\\end{align}");
        assert_eq!(code, ["code 0-1 \"\\\\begin{align}\\\\end{align}\""]);
    }

    #[test]
    fn test_read_ends_a_paragraph_but_not_what_is_around_it() {
        // Given / When
        let after = environments("a\n\\begin{align}\n\\end{align}");
        let outside = environments("> \\begin{align}\n\n\\end{align}");

        // Then
        assert_eq!(after.len(), 2, "{after:?}");
        assert!(after[1].starts_with("amsmath numbered 1-3"), "{after:?}");
        assert!(outside[1].starts_with(" paragraph 0-1"), "{outside:?}");
    }

    #[test]
    fn test_read_takes_off_the_indentation_of_the_first_line() {
        // Given / When
        let outline = environments("  \\begin{align}\n   a\n b\n  \\end{align}");

        // Then
        let content = "\\begin{align}\n a\nb\n\\end{align}";
        assert_eq!(outline, [format!("amsmath numbered 0-4 {content:?}")]);
    }

    #[test]
    fn test_starts_asks_for_the_closing() {
        // Given
        let options = Options {
            syntax: Syntax::MYST.with(Feature::AmsMath),
            ..Options::myst(1)
        };
        let starts = |text| starts(&State::new(text, &options), 0);

        // When / Then
        assert!(starts("\\begin{align}\n\\end{align}"));
        assert!(!starts("\\begin{align}\n"));
    }

    #[test]
    fn test_extent_stays_within_the_block_around() {
        // Given
        let state = state("\\begin{align}\n\n\\end{align}\n\\end{align}");

        // When / Then
        assert_eq!(extent(&state, 0, 4), Some(("align", 2)));
        assert_eq!(extent(&state, 0, 2), None);
    }

    #[test]
    fn test_opened_and_closed_find_the_name() {
        // Given / When / Then
        assert_eq!(opened("\\begin{Bmatrix*} a"), Some("Bmatrix*"));
        assert_eq!(opened("\\begin{Align}"), None);
        assert_eq!(opened("\\begin{align"), None);
        assert_eq!(closed("a \\end{b} \\end{align} \t"), Some("align"));
        assert_eq!(closed("\\end{align} \\end{b}"), None);
        assert_eq!(closed("end{align}"), None);
    }

    #[test]
    fn test_is_known_allows_one_star() {
        // Given / When / Then
        assert_eq!(
            ["align", "align*", "align**", "*", ""].map(is_known),
            [true, true, false, false, false]
        );
    }
}
