//! What stands between lines of backticks, tildes or colons. The latter are
//! `MyST`'s `colon_fence`, which markdown-it's `make_fence_rule` makes too.

use super::state::State;
use crate::characters::is_space;
use crate::options::Feature;
use crate::text::{Slice, Text};
use crate::tree::{BlockKind, Fence, FenceCharacter};

/// The fewest characters of a fence.
const SHORTEST: usize = 3;

/// Whether an opening fence of one of the `characters` is on `line`.
pub(super) fn starts(state: &State, line: usize, characters: &[FenceCharacter]) -> bool {
    opening(state, line, characters).is_some()
}

/// Reads the fence of one of the `characters` at line `start` and its content.
pub(super) fn read<'a>(
    state: &mut State<'a>,
    start: usize,
    end: usize,
    characters: &[FenceCharacter],
) -> Option<BlockKind<'a>> {
    let (character, length) = opening(state, start, characters)?;
    let opening = state.marks(start);
    let info_start = opening.content + length;
    let marker = state.slice(start, opening.content, info_start);
    let info = state.slice(start, info_start, opening.end);

    let mut content_end = start + 1;
    let mut closing = None;
    // A line indented less than the block around the fence ends that too.
    while content_end < end && (state.is_blank(content_end) || !state.is_outdented(content_end)) {
        closing = closing_on(state, content_end, marker);
        if closing.is_some() {
            break;
        }
        content_end += 1;
    }
    state.line = content_end + usize::from(closing.is_some());
    let indent = opening.indent.unwrap_or(0);
    Some(BlockKind::Fence(Fence {
        character,
        marker,
        info,
        content: Text::new(state.unindented_lines(start + 1, content_end, indent)),
        closing,
    }))
}

/// Which of the `characters` the opening fence on `line` is made of, and its
/// length.
fn opening(
    state: &State,
    line: usize,
    characters: &[FenceCharacter],
) -> Option<(FenceCharacter, usize)> {
    if state.is_code(line) {
        return None;
    }
    let content = state.content(line);
    let marker = state.first_byte(line)?;
    let length = run_length(content, marker);
    let character = match marker {
        // Text like ```` ```a``` ```` is code within a line.
        b'`' if !content[length..].contains('`') => FenceCharacter::Backtick,
        b'~' => FenceCharacter::Tilde,
        b':' => FenceCharacter::Colon,
        _ => return None,
    };
    (length >= SHORTEST && characters.contains(&character)).then_some((character, length))
}

/// The fence on `line` if it closes the one opened by `opening`: of the same
/// character, at least as long, and alone on its line. One of colons may have to
/// be exactly as long.
fn closing_on<'a>(state: &State<'a>, line: usize, opening: Slice) -> Option<Slice<'a>> {
    let marker = state.first_byte(line)?;
    if opening.text.as_bytes().first() != Some(&marker) || state.is_code(line) {
        return None;
    }
    let content = state.content(line);
    let length = run_length(content, marker);
    let start = state.marks(line).content;
    let is_exact = marker == b':' && state.syntax.has(Feature::ExactColonFence);
    let is_long_enough = if is_exact {
        length == opening.text.len()
    } else {
        length >= opening.text.len()
    };
    (is_long_enough && content[length..].bytes().all(is_space))
        .then(|| state.slice(line, start, start + length))
}

/// How many characters `marker` the `text` starts with.
fn run_length(text: &str, marker: u8) -> usize {
    text.bytes().take_while(|&byte| byte == marker).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Syntax;
    use crate::blocks::test_support::{outline, outline_with, slice, state};

    /// What fences of code are made of.
    const CODE: [FenceCharacter; 2] = [FenceCharacter::Backtick, FenceCharacter::Tilde];

    #[test]
    fn test_starts_for_three_backticks_or_tildes() {
        // Given
        let lines = [
            ("```", true),
            ("   ~~~ a ` b", true),
            ("``", false),
            ("``` a`b", false),
            ("    ```", false),
            ("--- a", false),
            (":::", false),
            ("", false),
        ];

        for (line, expected) in lines {
            // When
            let found = starts(&state(&format!("{line}\nx")), 0, &CODE);

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_read_knows_where_each_part_stands() {
        // Given
        let text = "> ~~~~ é\n>  a\n> ~~~\n>  ~~~~~  \n";
        let mut state = state(text);

        // When
        let quote = super::super::blockquote::read(&mut state, 0, 4);

        // Then
        let Some(BlockKind::BlockQuote(blocks)) = quote else {
            panic!("a quote: {quote:?}");
        };
        let BlockKind::Fence(fence) = &blocks[0].kind else {
            panic!("a fence: {blocks:?}");
        };
        assert_eq!(fence.character, FenceCharacter::Tilde);
        assert_eq!(fence.marker, slice(0, 2, "~~~~"));
        assert_eq!(fence.info, slice(0, 6, " é"));
        assert_eq!(fence.content.joined(), " a\n~~~");
        assert_eq!(fence.closing, Some(slice(3, 3, "~~~~~")));
        assert_eq!(state.line, 4);
    }

    #[test]
    fn test_read_takes_off_the_indentation_of_the_opening_fence() {
        // Given
        let text = "  ```\n   a\n b\n\n  ```\nc";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            ["fence \"\" 0-5 \" a\\nb\\n\"", "paragraph 5-6 \"c\""]
        );
    }

    #[test]
    fn test_read_ends_an_open_fence_with_the_block_around_it() {
        // Given
        let text = "- ```\n  a\n\nb\n\n```";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-3",
                " item 0-3",
                "  fence \"\" 0-3 \"a\\n\"",
                "paragraph 3-4 \"b\"",
                "fence \"\" 5-6 \"\"",
            ]
        );
    }

    #[test]
    fn test_opening_gives_the_character_and_length_of_the_fence() {
        // Given / When / Then
        assert_eq!(
            opening(&state("````` a"), 0, &CODE),
            Some((FenceCharacter::Backtick, 5))
        );
        assert_eq!(opening(&state("a"), 0, &CODE), None);
        assert_eq!(
            opening(&state(":::a:"), 0, &[FenceCharacter::Colon]),
            Some((FenceCharacter::Colon, 3))
        );
    }

    #[test]
    fn test_closing_on_needs_a_fence_as_long_and_alone() {
        // Given
        let state = state("~~~~\n~~~\n~~~~ a\n````\n    ~~~~\n ~~~~~ \n");
        let opening = slice(0, 0, "~~~~");

        // When
        let closing = [1, 2, 3, 4, 5].map(|line| closing_on(&state, line, opening).is_some());

        // Then
        assert_eq!(closing, [false, false, false, false, true]);
    }

    #[test]
    fn test_a_fence_of_colons_may_need_as_many_to_close() {
        // Given
        let text = "::::a\n:::\n:::::\n::::\nb";
        let myst = Syntax::MYST.with(Feature::ColonFence);

        // When
        let any = outline_with(text, myst);
        let exact = outline_with(text, myst.with(Feature::ExactColonFence));

        // Then
        assert_eq!(any[0], "fence \"a\" 0-3 \":::\"");
        assert_eq!(exact[0], "fence \"a\" 0-4 \":::\\n:::::\"");
        assert_eq!(
            outline(text),
            ["paragraph 0-5 \"::::a\\n:::\\n:::::\\n::::\\nb\""]
        );
    }

    #[test]
    fn test_run_length_counts_from_the_start() {
        // Given / When / Then
        assert_eq!(run_length("``a`", b'`'), 2);
        assert_eq!(run_length("a", b'`'), 0);
    }
}
