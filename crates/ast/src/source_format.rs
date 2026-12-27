use std::path::Path;

use serde::{Deserialize, Serialize};

/// The markup a document is written in, which its path's suffix says.
///
/// The only code that knows the suffixes: what a path is a document of, and
/// what the document is called without its suffix (its *docname*, as Sphinx
/// says), is asked here. A project knows a document by its path from the
/// source root, ending in the [`Self::suffix`] of its format; an author
/// usually names it by its docname, and so does its page's address. Such a
/// name is therefore looked up among the documents there are
/// ([`find_named_document`]) rather than completed to a path.
///
/// Suffixes are matched case-sensitively, as Bazel's `srcs` and Sphinx's
/// `source_suffix` match them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    /// reStructuredText.
    Rst,
    /// `MyST` Markdown.
    Markdown,
}

impl SourceFormat {
    /// Every format, in the order a docname is looked up in.
    pub const ALL: [Self; 2] = [Self::Rst, Self::Markdown];

    /// The suffix a document of this format has, its dot included.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Rst => ".rst",
            Self::Markdown => ".md",
        }
    }

    /// The format of the document at `path`, or `None` when it has the
    /// suffix of none — or is named by nothing but one.
    #[must_use]
    pub fn of_path(path: &str) -> Option<Self> {
        split_suffix(path).map(|(_, format)| format)
    }

    /// The directive `name` as an author writes it in this format, for a
    /// message to name it by: `.. note::` or `{note}`.
    #[must_use]
    pub fn directive(self, name: &str) -> String {
        match self {
            Self::Rst => format!(".. {name}::"),
            Self::Markdown => format!("{{{name}}}"),
        }
    }

    /// The role `name` holding `text` as an author writes it in this format,
    /// for a message to suggest: ``:ref:`text` `` or `` {ref}`text` ``.
    #[must_use]
    pub fn role(self, name: &str, text: &str) -> String {
        match self {
            Self::Rst => format!(":{name}:`{text}`"),
            Self::Markdown => format!("{{{name}}}`{text}`"),
        }
    }

    /// The docname of the document at `path`: `api/client` for
    /// `api/client.rst`. A path without a format's suffix is its own.
    #[must_use]
    pub fn docname(path: &str) -> &str {
        split_suffix(path).map_or(path, |(docname, _)| docname)
    }

    /// The path of the document of this format called `docname`.
    #[must_use]
    pub fn path_of(self, docname: &str) -> String {
        format!("{docname}{}", self.suffix())
    }
}

/// `path` split into its docname and the format its suffix names.
fn split_suffix(path: &str) -> Option<(&str, SourceFormat)> {
    // `Path::extension` rather than a suffix test: a file called `.rst` has
    // no name left without it, and is no document.
    let extension = Path::new(path).extension()?.to_str()?;
    SourceFormat::ALL.into_iter().find_map(|format| {
        let docname = path.strip_suffix(format.suffix())?;
        (format.suffix().strip_prefix('.') == Some(extension)).then_some((docname, format))
    })
}

/// What `find` knows about the document called `docname`, asked for one path
/// per format.
///
/// A project holding the docname in two formats is refused as a whole
/// (`document.duplicate-name`). Only the editor still answers for one, and it
/// takes the first format of [`SourceFormat::ALL`]: leaving the name
/// unresolved would report every link to the page on top of the one mistake.
pub fn find_docname<T>(docname: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    SourceFormat::ALL
        .into_iter()
        .find_map(|format| find(&format.path_of(docname)))
}

/// What `find` knows about the document an author calls `name`, a path from
/// the source root with or without its suffix.
///
/// `find` is asked for `name` itself first, so a name written with its suffix
/// is that very document, and then for each path [`find_docname`] tries. That
/// makes at most three lookups, whatever the number of documents.
pub fn find_named_document<T>(name: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    find(name).or_else(|| find_docname(name, find))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The document of `known` that `name` names.
    fn found<'a>(name: &str, known: &BTreeSet<&'a str>) -> Option<&'a str> {
        find_named_document(name, |path| known.get(path).copied())
    }

    #[test]
    fn test_of_path_reads_the_suffix() {
        // Given / When / Then
        assert_eq!(
            SourceFormat::of_path("guide/intro.rst"),
            Some(SourceFormat::Rst)
        );
        assert_eq!(
            SourceFormat::of_path("guide/intro.md"),
            Some(SourceFormat::Markdown)
        );
    }

    #[test]
    fn test_of_path_refuses_what_is_no_document() {
        // Given
        let paths = [
            "intro",
            "notes.txt",
            "intro.RST",
            ".rst",
            "guide/.md",
            "xrst",
            "",
        ];

        for path in paths {
            // When / Then
            assert_eq!(SourceFormat::of_path(path), None, "{path}");
        }
    }

    #[test]
    fn test_directive_is_spelled_as_the_format_writes_it() {
        // Given / When / Then
        assert_eq!(SourceFormat::Rst.directive("c:macro"), ".. c:macro::");
        assert_eq!(SourceFormat::Markdown.directive("c:macro"), "{c:macro}");
    }

    #[test]
    fn test_role_is_spelled_as_the_format_writes_it() {
        // Given / When / Then
        assert_eq!(SourceFormat::Rst.role("std:ref", "a"), ":std:ref:`a`");
        assert_eq!(SourceFormat::Markdown.role("std:ref", "a"), "{std:ref}`a`");
    }

    #[test]
    fn test_docname_drops_one_suffix() {
        // Given / When / Then
        assert_eq!(SourceFormat::docname("api/client.rst"), "api/client");
        assert_eq!(SourceFormat::docname("api/client.md"), "api/client");
        assert_eq!(SourceFormat::docname("notes.rst.rst"), "notes.rst");
        assert_eq!(SourceFormat::docname("whatsnew/3.12.rst"), "whatsnew/3.12");
    }

    #[test]
    fn test_docname_keeps_a_path_without_a_suffix() {
        // Given / When / Then
        assert_eq!(SourceFormat::docname("whatsnew/3.12"), "whatsnew/3.12");
        assert_eq!(SourceFormat::docname("guide/.rst"), "guide/.rst");
    }

    #[test]
    fn test_path_of_is_the_inverse_of_docname_and_of_path() {
        for format in SourceFormat::ALL {
            // When
            let path = format.path_of("guide/intro");

            // Then
            assert_eq!(SourceFormat::docname(&path), "guide/intro");
            assert_eq!(SourceFormat::of_path(&path), Some(format));
        }
    }

    #[test]
    fn test_split_suffix_gives_both_parts() {
        // Given / When / Then
        assert_eq!(
            split_suffix("a/b.md"),
            Some(("a/b", SourceFormat::Markdown))
        );
        assert_eq!(split_suffix("a/b"), None);
    }

    #[test]
    fn test_find_named_document_finds_either_format_by_its_docname() {
        // Given
        let known = BTreeSet::from(["intro.rst", "usage.md"]);

        // When / Then
        assert_eq!(found("intro", &known), Some("intro.rst"));
        assert_eq!(found("usage", &known), Some("usage.md"));
        assert_eq!(found("missing", &known), None);
    }

    #[test]
    fn test_find_named_document_takes_a_name_with_its_suffix_at_its_word() {
        // Given — `intro.md` is no name of `intro.rst`
        let known = BTreeSet::from(["intro.rst", "usage.md"]);

        // When / Then
        assert_eq!(found("usage.md", &known), Some("usage.md"));
        assert_eq!(found("intro.md", &known), None);
    }

    #[test]
    fn test_find_named_document_finds_a_docname_that_looks_like_a_path() {
        // Given — the page `notes.md.html`, written in reStructuredText
        let known = BTreeSet::from(["notes.md.rst"]);

        // When / Then
        assert_eq!(found("notes.md", &known), Some("notes.md.rst"));
    }

    #[test]
    fn test_find_docname_does_not_read_a_suffix_in_the_docname() {
        // Given — the page `intro.rst.html` is not `intro.rst`'s
        let known = BTreeSet::from(["intro.rst"]);

        // When
        let document = find_docname("intro.rst", |path| known.get(path).copied());

        // Then
        assert_eq!(document, None);
    }

    #[test]
    fn test_find_docname_takes_the_first_format_of_a_contested_name() {
        // Given
        let known = BTreeSet::from(["a.md", "a.rst"]);

        // When
        let document = find_docname("a", |path| known.get(path).copied());

        // Then
        assert_eq!(document, Some("a.rst"));
    }
}
