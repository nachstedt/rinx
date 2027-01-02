//! Resolving a document name — what `:doc:` writes, and one of the kinds
//! `:any:` searches — to a document of this site.
//!
//! The name is relative to the referencing document, or to the source root
//! with a leading `/`, which is [`rinx_toctree::resolve_document`]'s rule — the
//! one a `.. toctree::` entry follows too, so a page a toctree reaches under a
//! name is linked by `:doc:` under the same name.

use rinx_index::ProjectIndex;
use rinx_toctree::PathFault;

use crate::broken_link::{BrokenLinkKind, PathConstruct};

/// The path of the document `target` names when written in the
/// document at `doc_path`, borrowed from `index`, or `None` when this site
/// has no such document.
///
/// A document with no title is found as well as a titled one: a `:doc:` to
/// it still links, showing `<no title>` as Sphinx does.
pub(crate) fn resolve_document<'a>(
    index: &'a ProjectIndex,
    doc_path: &str,
    target: &str,
) -> Option<&'a str> {
    let written_in = index.written_in(doc_path);
    rinx_toctree::resolve_document(written_in, target, |path| index.find_document(path))
}

/// `missed`, what a reference to `target` in the document at `doc_path` is that
/// reached no document, or that its path is to blame.
pub(crate) fn unless_path_fault(
    missed: BrokenLinkKind,
    construct: PathConstruct,
    index: &ProjectIndex,
    doc_path: &str,
    target: &str,
) -> BrokenLinkKind {
    let fault = PathFault::of(index.written_in(doc_path), target, |module| {
        index.has_module(module)
    });
    match fault {
        Some(fault) => BrokenLinkKind::WrongPath {
            construct,
            why: why(&fault, construct),
        },
        None => missed,
    }
}

/// What to tell the author of `fault`: in Markdown, where one slash may follow the
/// scheme of an address too, also how to have it read as one.
fn why(fault: &PathFault, construct: PathConstruct) -> String {
    match (fault, construct) {
        (PathFault::UnknownModule(message), PathConstruct::Link) => {
            format!(
                "{message}; for an address, list its scheme in `url_schemes` under `[myst]`, \
                 beside `https` and the others in use"
            )
        }
        _ => fault.message().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::ModuleName;

    fn index_of(documents: &[&str]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        index
            .documents
            .extend(documents.iter().map(ToString::to_string));
        index
    }

    #[test]
    fn test_resolve_document_is_relative_to_the_referencing_document() {
        // Given
        let index = index_of(&["guide/install.rst", "install.rst"]);

        // When
        let found = resolve_document(&index, "guide/intro.rst", "install");

        // Then
        assert_eq!(found, Some("guide/install.rst"));
    }

    #[test]
    fn test_resolve_document_finds_a_markdown_document() {
        // Given
        let index = index_of(&["guide/install.md", "guide/intro.rst"]);

        for target in ["install", "install.md"] {
            // When
            let found = resolve_document(&index, "guide/intro.rst", target);

            // Then
            assert_eq!(found, Some("guide/install.md"), "{target}");
        }
    }

    #[test]
    fn test_resolve_document_climbs_out_of_a_directory() {
        // Given
        let index = index_of(&["notes.rst"]);

        // When
        let found = resolve_document(&index, "guide/intro.rst", "../notes");

        // Then
        assert_eq!(found, Some("notes.rst"));
    }

    #[test]
    fn test_resolve_document_reads_a_leading_slash_from_the_source_root() {
        // Given
        let index = index_of(&["index.rst", "guide/index.rst"]);

        // When
        let found = resolve_document(&index, "guide/intro.rst", "/index");

        // Then
        assert_eq!(found, Some("index.rst"));
    }

    #[test]
    fn test_resolve_document_finds_a_titled_document_of_an_older_index() {
        // Given — an index that recorded the document only by its title
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("guide.rst".to_string(), "Guide".to_string());

        // When
        let found = resolve_document(&index, "index.rst", "guide");

        // Then
        assert_eq!(found, Some("guide.rst"));
    }

    #[test]
    fn test_resolve_document_finds_nothing_for_an_unknown_name() {
        // Given
        let index = index_of(&["index.rst"]);

        // When
        let found = resolve_document(&index, "index.rst", "missing");

        // Then
        assert_eq!(found, None);
    }

    /// A site of `maindocs` with a page of its own and one of `extdocs`.
    fn two_modules() -> ProjectIndex {
        ProjectIndex {
            site_module: ModuleName::new("maindocs").ok().into(),
            ..index_of(&["a.rst", "_external/extdocs/a.rst"])
        }
    }

    #[test]
    fn test_resolve_document_follows_a_path_into_either_module() {
        // Given
        let index = two_modules();
        let theirs = "_external/extdocs/a.rst";
        for (doc_path, target, expected) in [
            ("a.rst", "extdocs:/a", Some(theirs)),
            ("a.rst", "maindocs:/a", Some("a.rst")),
            (theirs, "maindocs:/a", Some("a.rst")),
            (theirs, "extdocs:/a", Some(theirs)),
            (theirs, "/a", Some(theirs)),
            ("a.rst", "/_external/extdocs/a", None),
            ("a.rst", "typo:/a", None),
        ] {
            // When
            let found = resolve_document(&index, doc_path, target);

            // Then
            assert_eq!(found, expected, "{target} in {doc_path}");
        }
    }

    #[test]
    fn test_unless_path_fault_blames_the_path_only_where_it_is_wrong() {
        // Given
        let index = two_modules();
        let why = |target| {
            let missed = BrokenLinkKind::DocReference;
            match unless_path_fault(missed, PathConstruct::Doc, &index, "a.rst", target) {
                BrokenLinkKind::WrongPath { why, .. } => Some(why),
                _ => None,
            }
        };

        // When / Then
        assert_eq!(why("none"), None);
        assert_eq!(why("extdocs:/none"), None);
        assert!(why("typo:/a").unwrap().contains("a module 'typo'"));
        let old = why("/external/extdocs+/a").unwrap();
        assert!(old.ends_with("write 'extdocs:/a'"), "{old}");
    }

    #[test]
    fn test_why_names_the_setting_for_schemes_to_a_link_alone() {
        // Given
        let fault = PathFault::UnknownModule("no module".to_string());

        // When / Then
        assert_eq!(why(&fault, PathConstruct::Doc), "no module");
        let link = why(&fault, PathConstruct::Link);
        assert!(link.contains("`url_schemes`"), "{link}");
        // The setting replaces the schemes known without it
        assert!(link.contains("beside `https`"), "{link}");
        let refused = PathFault::Refused("no".to_string());
        assert_eq!(why(&refused, PathConstruct::Link), "no");
    }
}
