//! The opening line of a directive's fence.

use rinx_markdown::Slice;

use crate::directives::placed_text::PlacedText;

/// What stands behind an opening fence, `{name} argument`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FenceMarker<'a> {
    /// The name between the braces.
    pub(crate) name: &'a str,
    /// The column of its opening brace.
    pub(crate) column: usize,
    /// The rest of the line, blanks aside.
    pub(in crate::directives) argument: PlacedText<'a>,
}

/// Reads `info`, the text behind an opening fence, or `None` when it names no
/// directive but a language.
pub(crate) fn read_fence_marker<'a>(info: &Slice<'a>) -> Option<FenceMarker<'a>> {
    let info = PlacedText {
        text: info.text.trim_end(),
        column: info.column,
    };
    let info = info.trim_start();
    let (written, argument) = info.split_first_word();
    let name = written.strip_prefix('{')?.strip_suffix('}')?;
    Some(FenceMarker {
        name,
        column: info.column,
        argument,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn info(text: &str) -> Slice<'_> {
        Slice {
            line: 2,
            column: 3,
            text,
        }
    }

    #[test]
    fn test_read_fence_marker_splits_name_and_argument() {
        // Given / When
        let marker = read_fence_marker(&info(" {py:function}  f(a, b) ")).unwrap();

        // Then
        assert_eq!((marker.name, marker.column), ("py:function", 4));
        assert_eq!(
            (marker.argument.text, marker.argument.column),
            ("f(a, b)", 19)
        );
    }

    #[test]
    fn test_read_fence_marker_leaves_a_language_alone() {
        // Given / When / Then
        for language in ["", "python", "{", "{a", "a}", "{a b}", "{a}b"] {
            assert_eq!(read_fence_marker(&info(language)), None, "{language}");
        }
        assert_eq!(read_fence_marker(&info("{}")).unwrap().name, "");
    }
}
