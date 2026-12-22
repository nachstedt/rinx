//! The `.. include::`s being followed, and whether another would repeat one.
//!
//! A port of docutils' `include_log`, which refuses an include only when the
//! same part of the same file is already being included: a file may include
//! another part of itself, or of a file that includes it. The parts written in
//! a set of files are finitely many, so this alone ends every recursion, but
//! only after trying them in every order. That is what the depth limit and
//! [`crate::expansion_budget`] are for.

use crate::directives::Clip;

/// One part of one file, as an `.. include::` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncludedPart {
    /// The loader's id for the file.
    pub(crate) file: String,
    /// The options selecting the part, as written.
    pub(crate) clip: Clip,
}

/// The include chain ending at `part` when `part` is already being included,
/// or `None` when it is not. `document` is the loader's id for the document
/// being parsed, which is open as a whole; `stack` holds the includes open in
/// it, outermost first.
///
/// The chain is rendered for the message because the offending edit may be in
/// any link of it, and an author looking at the innermost file has no way to
/// see how they got there. It starts at the document only when the document
/// is what repeats: a diagnostic says which document it was found in.
pub(crate) fn find_include_cycle(
    document: Option<&str>,
    stack: &[IncludedPart],
    part: &IncludedPart,
) -> Option<String> {
    let repeats_document =
        document.filter(|document| *document == part.file && part.clip == Clip::default());
    if repeats_document.is_none() && !stack.contains(part) {
        return None;
    }
    let chain: Vec<&str> = repeats_document
        .into_iter()
        .chain(stack.iter().map(|open| open.file.as_str()))
        .chain([part.file.as_str()])
        .collect();
    Some(chain.join(" -> "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The part of `file` from line `start` on, or all of it.
    fn part(file: &str, start: Option<i32>) -> IncludedPart {
        IncludedPart {
            file: file.to_string(),
            clip: Clip {
                start_line: start,
                ..Clip::default()
            },
        }
    }

    #[test]
    fn test_the_same_part_of_an_open_file_is_a_cycle() {
        // Given
        let stack = [part("a.rst", Some(1)), part("b.rst", None)];

        // When
        let chain = find_include_cycle(Some("guide.rst"), &stack, &part("a.rst", Some(1)));

        // Then
        assert_eq!(chain.as_deref(), Some("a.rst -> b.rst -> a.rst"));
    }

    #[test]
    fn test_another_part_of_an_open_file_is_no_cycle() {
        // Given
        let stack = [part("a.rst", Some(1))];

        // When / Then
        for start in [None, Some(0), Some(2)] {
            assert_eq!(
                find_include_cycle(None, &stack, &part("a.rst", start)),
                None
            );
        }
    }

    #[test]
    fn test_the_whole_document_is_open_from_the_start() {
        // Given
        let stack = [part("a.rst", None)];
        let document = Some("guide.rst");

        // When / Then
        assert_eq!(
            find_include_cycle(document, &stack, &part("guide.rst", None)).as_deref(),
            Some("guide.rst -> a.rst -> guide.rst")
        );
        assert_eq!(
            find_include_cycle(document, &stack, &part("guide.rst", Some(3))),
            None
        );
    }
}
