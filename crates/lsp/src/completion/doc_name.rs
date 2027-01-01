//! The names a `:doc:` completion writes for a document.
//!
//! The inverse of `rinx_toctree::resolve_document`, the one rule `:doc:` is
//! read by: whatever name is written here must resolve back to the document
//! it was made for, which the property tests below check.

use std::path::{Component, Path};

use rinx_ast::{SourceFormat, repository_root};

/// The name the document at `doc_path` reads the document at `target` by:
/// relative to the directory of `doc_path`, without its suffix, with
/// `..` to climb out of a directory.
#[must_use]
pub fn relative_doc_name(doc_path: &str, target: &str) -> String {
    relative_path(doc_path, written_stem(target))
}

/// The path of the file at `target` from the directory of `doc_path`.
#[must_use]
pub fn relative_path(doc_path: &str, target: &str) -> String {
    let directory = Path::new(doc_path).parent().unwrap_or(Path::new(""));
    let target = Path::new(target);
    let relative = pathdiff::diff_paths(target, directory).unwrap_or_else(|| target.into());
    relative
        .components()
        .map(|component| match component {
            Component::ParentDir => "..".into(),
            other => other.as_os_str().to_string_lossy(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The path of the file at `target` from the root of the repository of
/// `doc_path`, or `None` when it is not below that root, above which no path
/// written in the document leads.
#[must_use]
pub fn path_in_repository<'a>(doc_path: &str, target: &'a str) -> Option<&'a str> {
    target.strip_prefix(repository_root(doc_path))
}

/// The name the document at `doc_path` reads the document at `target` by from
/// the root of its repository: `/` and its path without its suffix. `None` as
/// for [`path_in_repository`].
#[must_use]
pub fn absolute_doc_name(doc_path: &str, target: &str) -> Option<String> {
    let target = path_in_repository(doc_path, target)?;
    Some(format!("/{}", written_stem(target)))
}

/// The document path `target` as a name is written: without its suffix —
/// unless what is left still ends in one, which a name would then be read as
/// already carrying.
fn written_stem(target: &str) -> &str {
    let stem = SourceFormat::docname(target);
    if SourceFormat::of_path(stem).is_some() {
        target
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_relative_path_keeps_the_suffix() {
        // When / Then
        assert_eq!(relative_path("guide/a.md", "b/c.md"), "../b/c.md");
        assert_eq!(relative_path("a.md", "b.md"), "b.md");
    }
    use proptest::prelude::*;
    use rinx_toctree::resolve_document;
    use std::collections::BTreeSet;

    /// What `name` names in `doc_path`, in a project of these two documents.
    fn resolved(doc_path: &str, name: &str, target: &str) -> Option<String> {
        let known = BTreeSet::from([doc_path, target]);
        resolve_document(doc_path, name, |path| {
            known.get(path).map(ToString::to_string)
        })
    }

    #[test]
    fn test_relative_doc_name_names_a_sibling_by_its_stem() {
        // When / Then
        assert_eq!(
            relative_doc_name("guide/intro.rst", "guide/setup.rst"),
            "setup"
        );
        assert_eq!(relative_doc_name("index.rst", "about.rst"), "about");
    }

    #[test]
    fn test_relative_doc_name_descends_into_a_directory() {
        // When / Then
        assert_eq!(
            relative_doc_name("index.rst", "guide/setup.rst"),
            "guide/setup"
        );
    }

    #[test]
    fn test_relative_doc_name_climbs_out_of_a_directory() {
        // When / Then
        assert_eq!(
            relative_doc_name("guide/deep/intro.rst", "api/index.rst"),
            "../../api/index"
        );
    }

    #[test]
    fn test_absolute_doc_name_starts_at_the_source_root() {
        // When / Then
        assert_eq!(
            absolute_doc_name("index.rst", "guide/setup.rst").as_deref(),
            Some("/guide/setup")
        );
    }

    #[test]
    fn test_absolute_doc_name_starts_at_the_root_of_the_documents_repository() {
        let other = "_external/extdocs/guide/setup.rst";
        for (doc_path, target, expected) in [
            ("_external/extdocs/index.rst", other, Some("/guide/setup")),
            ("index.rst", other, Some("/_external/extdocs/guide/setup")),
            // No path in a document leads out of its repository
            ("_external/extdocs/index.rst", "index.rst", None),
            ("_external/extdocs/index.rst", "_external/b/a.rst", None),
        ] {
            // Given / When
            let name = absolute_doc_name(doc_path, target);

            // Then
            assert_eq!(name.as_deref(), expected, "{target} in {doc_path}");
        }
    }

    #[test]
    fn test_written_stem_keeps_a_suffix_the_stem_would_be_read_as() {
        // When / Then
        assert_eq!(written_stem("guide/setup.rst"), "guide/setup");
        assert_eq!(written_stem("notes.rst.rst"), "notes.rst.rst");
        assert_eq!(written_stem("guide/usage.md"), "guide/usage");
        assert_eq!(written_stem("notes.md.rst"), "notes.md.rst");
    }

    /// The path of a document in either format, of one to three short,
    /// possibly dotted, segments.
    fn doc_paths() -> impl Strategy<Value = String> {
        let segments = prop::collection::vec("[a-z][a-z0-9_.-]{0,4}", 1..4)
            .prop_filter("no `.` or `..` segment", |segments| {
                segments.iter().all(|segment| !segment.ends_with('.'))
            });
        (segments, prop::sample::select(SourceFormat::ALL.to_vec()))
            .prop_map(|(segments, format)| format.path_of(&segments.join("/")))
    }

    proptest! {
        #[test]
        fn test_relative_doc_name_resolves_back_to_its_document(
            doc_path in doc_paths(),
            target in doc_paths(),
        ) {
            // Two documents of one name fail the build, so neither is named.
            prop_assume!(
                doc_path == target
                    || SourceFormat::docname(&doc_path) != SourceFormat::docname(&target)
            );

            // When
            let name = relative_doc_name(&doc_path, &target);

            // Then
            prop_assert_eq!(resolved(&doc_path, &name, &target), Some(target));
        }

        #[test]
        fn test_absolute_doc_name_resolves_back_to_its_document(
            doc_path in doc_paths(),
            target in doc_paths(),
        ) {
            // Two documents of one name fail the build, so neither is named.
            prop_assume!(
                doc_path == target
                    || SourceFormat::docname(&doc_path) != SourceFormat::docname(&target)
            );

            // When
            let name = absolute_doc_name(&doc_path, &target).unwrap();

            // Then
            prop_assert_eq!(resolved(&doc_path, &name, &target), Some(target));
        }
    }
}
