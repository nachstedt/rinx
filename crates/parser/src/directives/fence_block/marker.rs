//! The opening line of a directive's fence.

use std::collections::BTreeSet;

use rinx_markdown::Slice;

use crate::directives::placed_text::PlacedText;

/// What stands behind an opening fence, `{name} argument`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FenceMarker<'a> {
    /// The name between the braces.
    pub(crate) name: &'a str,
    /// Whether it stands in braces, as it does unless `fence_as_directive` has it.
    pub(crate) is_braced: bool,
    /// The column of its opening brace, or of the name itself.
    pub(crate) column: usize,
    /// The rest of the line, blanks aside.
    pub(in crate::directives) argument: PlacedText<'a>,
}

impl FenceMarker<'_> {
    /// How many characters the name takes, with its braces.
    pub(crate) fn width(&self) -> usize {
        let braces = if self.is_braced { "{}".len() } else { 0 };
        self.name.chars().count() + braces
    }
}

/// Reads `info`, the text behind an opening fence, or `None` when it names no
/// directive but a language.
pub(crate) fn read_fence_marker<'a>(info: &Slice<'a>) -> Option<FenceMarker<'a>> {
    let marker = read_first_word(info);
    let name = marker.name.strip_prefix('{')?.strip_suffix('}')?;
    Some(FenceMarker {
        name,
        is_braced: true,
        ..marker
    })
}

/// The same for one of `names`, those of `fence_as_directive`, which stand there
/// without braces.
pub(crate) fn read_bare_fence_marker<'a>(
    info: &Slice<'a>,
    names: &BTreeSet<String>,
) -> Option<FenceMarker<'a>> {
    let marker = read_first_word(info);
    names.contains(marker.name).then_some(marker)
}

/// The first word of `info` as the name, and what follows as the argument.
fn read_first_word<'a>(info: &Slice<'a>) -> FenceMarker<'a> {
    let info = PlacedText {
        text: info.text.trim_end(),
        column: info.column,
    };
    let info = info.trim_start();
    let (name, argument) = info.split_first_word();
    FenceMarker {
        name,
        is_braced: false,
        column: info.column,
        argument,
    }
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
    fn test_read_bare_fence_marker_takes_the_names_it_is_given() {
        // Given
        let names = BTreeSet::from(["note".to_string()]);

        // When
        let marker = read_bare_fence_marker(&info(" note a b"), &names).unwrap();

        // Then
        assert_eq!((marker.name, marker.argument.text), ("note", "a b"));
        assert_eq!((marker.column, marker.width()), (4, 4));
        assert_eq!(read_fence_marker(&info("{note}")).unwrap().width(), 6);
        for other in ["{note}", "notes", ""] {
            assert_eq!(
                read_bare_fence_marker(&info(other), &names),
                None,
                "{other}"
            );
        }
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
