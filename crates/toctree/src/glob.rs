//! Matching a `:glob:` entry's pattern against the project's document names.
//!
//! Sphinx globs with `sphinx.util.matching.patfilter`, whose translation is
//! [`SphinxPattern`]'s — the one this crate shares with the editor's
//! `exclude_patterns`, so a pattern means one thing wherever it is written.
//! On top of it, [`matching_documents`] excludes the document the toctree is
//! written in, as Sphinx does.

use rinx_ast::{SourceFormat, WrittenIn};

use crate::pattern::SphinxPattern;

/// Every document in `universe` that `pattern` matches, excluding the one it is
/// `written_in`, in the order of their docnames.
///
/// `universe` has document paths, `pattern` a normalized one from
/// the source root. An author writes a pattern against docnames: `api/*`
/// matches `api/client.rst`. One ending in a format's suffix matches whole
/// paths too, as a plain entry may be written with its suffix: `api/*.md`
/// picks the Markdown documents.
///
/// A pattern stays in the repository that it starts in: `**` in a document here
/// matches none of another module, whose documents lie in the same tree.
///
/// The result is sorted because a glob's expansion order is otherwise the
/// arbitrary order documents happened to be indexed in, and that order decides
/// navigation order, page order and section numbers. Sphinx sorts for the same
/// reason, by docname: `a` comes before `a-b`, though `a-b.rst` comes before
/// `a.rst`.
pub fn matching_documents<'a>(
    pattern: &str,
    universe: impl IntoIterator<Item = &'a str>,
    written_in: WrittenIn<'_>,
) -> Vec<&'a str> {
    let matcher = SphinxPattern::new(pattern);
    let repository = written_in.repository_root_of(pattern);
    let names_a_format = SourceFormat::of_path(pattern).is_some();

    let mut hits: Vec<&str> = universe
        .into_iter()
        .filter(|path| *path != written_in.doc_path())
        .filter(|path| written_in.repository_root_of(path) == repository)
        .filter(|path| {
            matcher.is_match(SourceFormat::docname(path))
                || (names_a_format && matcher.is_match(path))
        })
        .collect();
    hits.sort_unstable_by_key(|path| (SourceFormat::docname(path), *path));
    hits.dedup();
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIVERSE: [&str; 6] = [
        "index.rst",
        "intro.rst",
        "api/client.rst",
        "api/server.rst",
        "api/deep/internals.rst",
        "guide/setup.rst",
    ];

    fn matches(pattern: &str) -> Vec<&'static str> {
        matching_documents(pattern, UNIVERSE, WrittenIn::new("index.rst", None))
    }

    #[test]
    fn test_a_pattern_matches_no_document_of_another_repository() {
        // Given
        let universe = ["a.rst", "_external/b/a.rst", "_external/c/a.rst"];
        let matched =
            |pattern| matching_documents(pattern, universe, WrittenIn::new("index.rst", None));

        // When / Then
        assert_eq!(matched("**"), ["a.rst"]);
        assert_eq!(matched("_external/**"), Vec::<&str>::new());
        assert_eq!(matched("_external/b/**"), ["_external/b/a.rst"]);
        assert_eq!(matched("_external/b/*.rst"), ["_external/b/a.rst"]);
    }

    #[test]
    fn test_star_does_not_cross_a_separator() {
        // Given / When
        let matched = matches("api/*");

        // Then — `api/deep/internals` is one level deeper, so it is excluded.
        assert_eq!(matched, vec!["api/client.rst", "api/server.rst"]);
    }

    #[test]
    fn test_double_star_crosses_separators() {
        // Given / When
        let matched = matches("api/**");

        // Then
        assert_eq!(
            matched,
            vec!["api/client.rst", "api/deep/internals.rst", "api/server.rst"]
        );
    }

    #[test]
    fn test_question_mark_matches_one_character() {
        // Given / When
        let matched = matching_documents("intr?", UNIVERSE, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["intro.rst"]);
    }

    #[test]
    fn test_character_class_matches_one_of_its_members() {
        // Given / When
        let matched = matching_documents("api/[cs]*", UNIVERSE, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["api/client.rst", "api/server.rst"]);
    }

    #[test]
    fn test_results_are_sorted() {
        // Given — the universe is deliberately not in sorted order.
        let universe = ["b/two.rst", "b/one.rst", "b/three.rst"];

        // When
        let matched = matching_documents("b/*", universe, WrittenIn::new("index.rst", None));

        // Then — expansion order decides nav order and section numbers, so it
        // must not depend on indexing order.
        assert_eq!(matched, vec!["b/one.rst", "b/three.rst", "b/two.rst"]);
    }

    #[test]
    fn test_owner_is_excluded_from_its_own_glob() {
        // Given — a toctree in `index` globbing everything at the top level.
        let universe = ["index.rst", "intro.rst"];

        // When
        let matched = matching_documents("*", universe, WrittenIn::new("index.rst", None));

        // Then — a document must not list itself, which would be a cycle.
        assert_eq!(matched, vec!["intro.rst"]);
    }

    #[test]
    fn test_braces_stay_literal() {
        // Given — Sphinx has no alternation, so this matches a document
        // actually named `a{b,c}` and nothing else.
        let universe = ["ab.rst", "ac.rst", "a{b,c}.rst"];

        // When
        let matched = matching_documents("a{b,c}", universe, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["a{b,c}.rst"]);
    }

    #[test]
    fn test_a_pattern_matching_nothing_returns_empty() {
        // Given / When
        let matched = matches("nope/*");

        // Then
        assert!(matched.is_empty());
    }

    #[test]
    fn test_an_unclosed_class_matches_a_literal_bracket() {
        // Given — an unclosed character class, which Sphinx reads literally.
        let matched = matching_documents(
            "api/[unclosed",
            ["api/[unclosed.rst", "api/u.rst"],
            WrittenIn::new("index.rst", None),
        );

        // Then
        assert_eq!(matched, vec!["api/[unclosed.rst"]);
    }

    #[test]
    fn test_double_star_matches_inside_a_component() {
        // Given — `globset` refuses this pattern; Sphinx reads `**` as `.*`.
        let matched = matching_documents("api**", UNIVERSE, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(
            matched,
            vec!["api/client.rst", "api/deep/internals.rst", "api/server.rst"]
        );
    }

    #[test]
    fn test_results_are_sorted_by_docname() {
        // Given — `-` sorts before the `.` of a suffix, but after the end of
        // a name
        let universe = ["a-b.rst", "a.rst"];

        // When
        let matched = matching_documents("*", universe, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["a.rst", "a-b.rst"]);
    }

    #[test]
    fn test_results_of_both_formats_are_sorted_by_docname() {
        // Given
        let universe = ["a-b.rst", "a.md", "b.md", "a-c.md"];

        // When
        let matched = matching_documents("*", universe, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["a.md", "a-b.rst", "a-c.md", "b.md"]);
    }

    #[test]
    fn test_a_pattern_with_a_suffix_matches_documents_of_that_format() {
        // Given
        let universe = ["api/client.rst", "api/server.md"];

        // When
        let restructured =
            matching_documents("api/*.rst", universe, WrittenIn::new("index.rst", None));
        let markdown = matching_documents("api/*.md", universe, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(restructured, vec!["api/client.rst"]);
        assert_eq!(markdown, vec!["api/server.md"]);
    }

    #[test]
    fn test_a_pattern_without_a_suffix_never_matches_a_suffix() {
        // Given — both suffixes end in what the pattern ends in
        let universe = ["api/client.rst", "api/word.md"];

        // When
        let matched = matching_documents("api/*[td]", universe, WrittenIn::new("index.rst", None));

        // Then
        assert_eq!(matched, vec!["api/client.rst", "api/word.md"]);
        assert!(
            matching_documents("api/*.*", universe, WrittenIn::new("index.rst", None)).is_empty()
        );
    }
}
