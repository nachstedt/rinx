//! How a path an author writes becomes one from the source root.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::control_characters::escape_control_characters;

/// Normalizes a path, resolving `.` and `..` components as POSIX does: a `..`
/// that climbs above the start of a relative path stays at its front, and one
/// at the root of the file system goes nowhere.
#[must_use]
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match normalized.components().next_back() {
                Some(Component::Normal(_)) => {
                    normalized.pop();
                }
                None | Some(Component::ParentDir) => normalized.push(component),
                Some(_) => {}
            },
            _ => normalized.push(component),
        }
    }
    normalized
}

/// A path an author wrote that leads above the source root, where no build
/// reads a file: no label of a repository names one outside of it.
///
/// One that climbs above the root and comes back (`../docs/a.png`) is such a
/// path too, since nothing in the project says what its root is called.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AboveSourceRoot {
    written: String,
    path: PathBuf,
}

impl AboveSourceRoot {
    /// For the file at `path` above the source root, which a file up there, such
    /// as an entity schema, names without climbing itself.
    #[must_use]
    pub fn named_from_above(path: PathBuf) -> Self {
        Self {
            written: path.to_string_lossy().into_owned(),
            path,
        }
    }

    /// Where the path leads from the source root: normalized, starting with
    /// `..`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// [`Self::path`], owned.
    #[must_use]
    pub fn into_path(self) -> PathBuf {
        self.path
    }
}

/// The path as written and what is wrong with it, to follow what it is for:
/// `cannot read {}`, `image {}`.
impl fmt::Display for AboveSourceRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "'{}': the path leads above the source root, where no build reads a file — have the \
             file below that root and change the path",
            escape_control_characters(&self.written)
        )
    }
}

impl std::error::Error for AboveSourceRoot {}

/// The directory at the source root that holds the files of other modules, each
/// in a directory of its name. `rules/project_path.bzl` names them so, and
/// refuses a directory of this name in a repository (ADR-057).
const EXTERNAL_DIRECTORY: &str = "_external/";

/// Where the repository of the file at `path` starts, from the source root:
/// `_external/<module>/` for one of another module, and otherwise nothing.
///
/// What a leading `/` in that file stands for, and above which no path written
/// in it leads.
#[must_use]
pub fn repository_root(path: &str) -> &str {
    let module = path
        .strip_prefix(EXTERNAL_DIRECTORY)
        .and_then(|rest| rest.find('/'));
    match module {
        Some(length) if length > 0 => &path[..=EXTERNAL_DIRECTORY.len() + length],
        _ => "",
    }
}

/// Resolves the path of a file that an author wrote inside `doc_path` into a
/// path from the source root.
///
/// docutils' rule, and the one every file-naming construct in this crate
/// follows: a leading `/` means "from the root of the document's repository"
/// ([`repository_root`]), which is the source root for all but the documents of
/// another module, not "from the filesystem root"; anything else resolves
/// against the directory holding `doc_path`. `..` components are resolved, so
/// the result is a key that the bundler, the validator, the renderer, the
/// include loader and the embedder all agree on.
///
/// Shared rather than reimplemented per construct because disagreement here is
/// invisible and expensive: two phases resolving `../shared/logo.png`
/// differently means one of them silently looks at the wrong file.
///
/// A document named by an absolute path, or by one that itself starts with
/// `..`, says nothing about where its source root is. A path relative to it
/// then leads wherever it does on the disk.
///
/// # Errors
///
/// Fails for a path that leads above the root of the document's repository, if
/// only on its way.
pub fn resolve_from_document(written: &str, doc_path: &str) -> Result<PathBuf, AboveSourceRoot> {
    let (root, doc_path) = doc_path.split_at(repository_root(doc_path).len());
    let path = normalize_path(&from_repository_root(written, doc_path));
    let is_above = |path: &Path| path.components().next() == Some(Component::ParentDir);
    let knows_root = written.starts_with('/') || !is_above(&normalize_path(Path::new(doc_path)));
    if knows_root && is_above(&path) {
        return Err(AboveSourceRoot {
            written: written.to_string(),
            path,
        });
    }
    Ok(below(root, path))
}

/// Resolves the name of a document that an author wrote inside `doc_path` into
/// a path from the source root. It stops climbing at the root of the document's
/// repository: Sphinx's `docname_join`. A file's path does not stop there, so it
/// is for [`resolve_from_document`].
#[must_use]
pub fn resolve_document_name(written: &str, doc_path: &str) -> PathBuf {
    let (root, doc_path) = doc_path.split_at(repository_root(doc_path).len());
    let path = normalize_path(&from_repository_root(written, doc_path))
        .components()
        .filter(|component| *component != Component::ParentDir)
        .collect();
    below(root, path)
}

/// `path` from `root`, a [`repository_root`].
fn below(root: &str, path: PathBuf) -> PathBuf {
    if root.is_empty() {
        return path;
    }
    Path::new(root)
        .components()
        .chain(path.components())
        .collect()
}

/// `written` in the document at `doc_path`, a path from the root of its
/// repository, from that root, its `.` and `..` left in it.
fn from_repository_root(written: &str, doc_path: &str) -> PathBuf {
    match written.strip_prefix('/') {
        Some(from_root) => PathBuf::from(from_root),
        None => Path::new(doc_path)
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(written),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_file_named_from_above_is_called_by_its_path() {
        // Given / When
        let above = AboveSourceRoot::named_from_above(PathBuf::from("../cfg/a.txt"));

        // Then
        assert_eq!(above.path(), Path::new("../cfg/a.txt"));
        assert!(above.to_string().starts_with("'../cfg/a.txt': the path"));
    }

    #[test]
    fn test_normalize_path_basic() {
        // Given
        let path = std::path::Path::new("a/b/c");

        // When
        let normalized = normalize_path(path);

        // Then
        assert_eq!(normalized, std::path::PathBuf::from("a/b/c"));
    }
    #[test]
    fn test_normalize_path_current_dir() {
        // Given
        let path1 = std::path::Path::new("a/./c");
        let path2 = std::path::Path::new("./a/b");

        // When
        let normalized1 = normalize_path(path1);
        let normalized2 = normalize_path(path2);

        // Then
        assert_eq!(normalized1, std::path::PathBuf::from("a/c"));
        assert_eq!(normalized2, std::path::PathBuf::from("a/b"));
    }
    #[test]
    fn test_normalize_path_parent_dir() {
        // Given
        let path1 = std::path::Path::new("a/b/../c");
        let path2 = std::path::Path::new("a/b/../../c");

        // When
        let normalized1 = normalize_path(path1);
        let normalized2 = normalize_path(path2);

        // Then
        assert_eq!(normalized1, std::path::PathBuf::from("a/c"));
        assert_eq!(normalized2, std::path::PathBuf::from("c"));
    }
    #[test]
    fn test_normalize_path_complex() {
        // Given
        let path1 = std::path::Path::new("a/./b/../c/d/./../e");
        let path2 = std::path::Path::new("/a/b/../c");

        // When
        let normalized1 = normalize_path(path1);
        let normalized2 = normalize_path(path2);

        // Then
        assert_eq!(normalized1, std::path::PathBuf::from("a/c/e"));
        assert_eq!(normalized2, std::path::PathBuf::from("/a/c"));
    }
    #[test]
    fn test_normalize_path_above_root() {
        // Given
        let path1 = std::path::Path::new("../a");
        let path2 = std::path::Path::new("a/../../b");
        let path3 = std::path::Path::new("/../a");

        // When
        let normalized1 = normalize_path(path1);
        let normalized2 = normalize_path(path2);
        let normalized3 = normalize_path(path3);

        // Then
        assert_eq!(normalized1, std::path::PathBuf::from("../a"));
        assert_eq!(normalized2, std::path::PathBuf::from("../b"));
        assert_eq!(normalized3, std::path::PathBuf::from("/a"));
    }
    #[test]
    fn test_normalize_path() {
        assert_eq!(normalize_path(Path::new("a/b/../c")), PathBuf::from("a/c"));
        assert_eq!(normalize_path(Path::new("a/./b")), PathBuf::from("a/b"));
        assert_eq!(normalize_path(Path::new("a/b/c")), PathBuf::from("a/b/c"));

        // Edge cases with excessive ParentDir
        assert_eq!(normalize_path(Path::new("..")), PathBuf::from(".."));
        assert_eq!(
            normalize_path(Path::new("a/../../../b")),
            PathBuf::from("../../b")
        );
        assert_eq!(normalize_path(Path::new("a/..")), PathBuf::from(""));
    }

    #[test]
    fn test_resolve_from_document_refuses_what_leads_above_the_source_root() {
        // Given / When / Then — the last two come back into a folder that
        // only looks like the root
        for (written, doc_path, expected) in [
            ("../a.txt", "index.md", "../a.txt"),
            ("../a.txt", "./index.md", "../a.txt"),
            ("../../x/./a.txt", "guide/index.md", "../x/a.txt"),
            ("/../a.txt", "guide/index.md", "../a.txt"),
            ("/../a.txt", "/work/docs/index.md", "../a.txt"),
            ("x/../../../a.txt", "index.md", "../../a.txt"),
            ("..", "index.md", ".."),
            ("../docs/a.txt", "index.md", "../docs/a.txt"),
            ("../../guide/a.txt", "guide/index.md", "../guide/a.txt"),
        ] {
            let above = resolve_from_document(written, doc_path).expect_err(written);
            assert_eq!(above.path(), Path::new(expected), "{written} in {doc_path}");
            assert!(above.to_string().starts_with(&format!("'{written}': ")));
            assert_eq!(above.into_path(), PathBuf::from(expected));
        }
    }

    #[test]
    fn test_resolve_from_document_follows_the_disk_where_the_root_is_unknown() {
        // Given / When / Then
        for (written, doc_path, expected) in [
            ("../a.txt", "/work/docs/index.md", "/work/a.txt"),
            ("../../../../a.txt", "/work/docs/index.md", "/a.txt"),
            ("a.txt", "../docs/index.md", "../docs/a.txt"),
            ("../../a.txt", "../docs/index.md", "../../a.txt"),
        ] {
            assert_eq!(
                resolve_from_document(written, doc_path),
                Ok(PathBuf::from(expected)),
                "{written} in {doc_path}"
            );
        }
    }

    #[test]
    fn test_above_source_root_is_told_on_one_line() {
        // Given
        let above = resolve_from_document("../a\nb", "index.rst").expect_err("above");

        // When / Then
        assert!(above.to_string().starts_with("'../a\\nb': "), "{above}");
    }

    #[test]
    fn test_resolve_document_name_stops_at_the_source_root() {
        // Given / When / Then
        for (written, doc_path, expected) in [
            ("../setup", "index.rst", "setup"),
            ("../../../a/setup", "guide/index.rst", "a/setup"),
            ("/../setup", "guide/index.rst", "setup"),
            ("../setup", "guide/index.rst", "setup"),
            ("setup", "guide/index.rst", "guide/setup"),
        ] {
            assert_eq!(
                resolve_document_name(written, doc_path),
                PathBuf::from(expected),
                "{written} in {doc_path}"
            );
        }
    }

    #[test]
    fn test_resolve_from_document_is_relative_to_the_documents_directory() {
        // Given / When
        let resolved = resolve_from_document("logo.png", "guide/intro.rst");

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("guide/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_treats_a_leading_slash_as_the_source_root() {
        // Given / When — docutils' rule, not the filesystem's
        let resolved = resolve_from_document("/shared/logo.png", "guide/intro.rst");

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("shared/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_walks_out_of_the_documents_directory() {
        // Given / When
        let resolved = resolve_from_document("../shared/logo.png", "guide/intro.rst");

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("shared/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_handles_a_document_at_the_source_root() {
        // Given a document with no directory component
        let resolved = resolve_from_document("logo.png", "index.rst");

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("logo.png")));
    }

    #[test]
    fn test_repository_root_is_the_directory_of_another_module() {
        for (path, expected) in [
            ("_external/extdocs/guide/a.rst", "_external/extdocs/"),
            ("_external/extdocs/a.rst", "_external/extdocs/"),
            // No file of a module, which is a directory there
            ("_external/a.rst", ""),
            ("_external//a.rst", ""),
            // Elsewhere, the name means nothing
            ("docs/_external/extdocs/a.rst", ""),
            ("_externals/extdocs/a.rst", ""),
            ("/_external/extdocs/a.rst", ""),
            ("a.rst", ""),
            ("", ""),
        ] {
            // Given / When / Then
            assert_eq!(repository_root(path), expected, "{path}");
        }
    }

    #[test]
    fn test_a_path_in_a_document_of_another_module_stays_in_its_repository() {
        for (written, expected) in [
            ("b.png", "_external/extdocs/guide/b.png"),
            ("../b.png", "_external/extdocs/b.png"),
            ("/b.png", "_external/extdocs/b.png"),
            ("/img/../b.png", "_external/extdocs/b.png"),
            (
                "/external/logo+/b.png",
                "_external/extdocs/external/logo+/b.png",
            ),
        ] {
            // Given
            let doc_path = "_external/extdocs/guide/a.rst";

            // When
            let resolved = resolve_from_document(written, doc_path);
            let named = resolve_document_name(written, doc_path);

            // Then
            assert_eq!(resolved, Ok(PathBuf::from(expected)), "{written}");
            assert_eq!(named, PathBuf::from(expected), "{written}");
        }
    }

    #[test]
    fn test_a_file_above_the_repository_of_another_module_is_refused() {
        for written in [
            "../../b.png",
            "/../b.png",
            "../../extdocs/b.png",
            "../../../b.png",
        ] {
            // Given / When
            let above = resolve_from_document(written, "_external/extdocs/guide/a.rst");

            // Then
            let above = above.expect_err(written);
            assert!(above.path().starts_with(".."), "{written}");
        }
    }

    #[test]
    fn test_the_name_of_a_document_stops_climbing_at_the_root_of_its_repository() {
        // Given / When
        let named = resolve_document_name("../../../b", "_external/extdocs/guide/a.rst");

        // Then
        assert_eq!(named, PathBuf::from("_external/extdocs/b"));
    }

    #[test]
    fn test_the_root_of_a_repository_has_no_slash_behind_it() {
        // Given / When
        let root = resolve_from_document("/", "_external/extdocs/a.rst").unwrap();

        // Then
        assert_eq!(root.to_string_lossy(), "_external/extdocs");
    }

    #[test]
    fn test_a_path_of_the_main_repository_reaches_another_module() {
        // Given / When
        let resolved = resolve_from_document("/_external/extdocs/b.png", "guide/a.rst");

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("_external/extdocs/b.png")));
    }
}
