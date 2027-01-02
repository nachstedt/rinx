//! How a path an author writes becomes one from the source root.

use std::borrow::Cow;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::control_characters::escape_control_characters;
use crate::module_path::{EXTERNAL_DIRECTORY, ModuleName, ModulePath, module_spelling};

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

/// The document or included file that a path is written in, which decides where the
/// path starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrittenIn<'a> {
    /// The file, by its path from the source root.
    doc_path: &'a str,
    /// The module whose files are at the source root, where that has a name.
    site_module: Option<&'a str>,
    /// Whether Bazel builds the project, which alone has modules.
    has_modules: bool,
}

impl<'a> WrittenIn<'a> {
    /// In the file at `doc_path`, a path from the source root, which has the files
    /// of `site_module`.
    #[must_use]
    pub fn new(doc_path: &'a str, site_module: Option<&'a ModuleName>) -> Self {
        Self {
            doc_path,
            site_module: site_module.map(ModuleName::as_str),
            has_modules: true,
        }
    }

    /// In the file at `doc_path` of a project that Bazel does not build, where a
    /// directory `_external/` is one like any other.
    #[must_use]
    pub const fn without_build(doc_path: &'a str) -> Self {
        Self {
            doc_path,
            site_module: None,
            has_modules: false,
        }
    }

    /// The [`repository_root`] of the file at `path`, in the project of this one.
    #[must_use]
    pub fn repository_root_of(self, path: &str) -> &str {
        if self.has_modules {
            repository_root(path)
        } else {
            ""
        }
    }

    /// Whether the file at `path` is in the same repository as this one.
    #[must_use]
    pub fn is_near(self, path: &str) -> bool {
        self.repository_root_of(path) == self.repository_root_of(self.doc_path)
    }

    /// The path of the file from the source root.
    #[must_use]
    pub const fn doc_path(self) -> &'a str {
        self.doc_path
    }

    /// The module whose files are at the source root, where that has a name.
    #[must_use]
    pub const fn site_module(self) -> Option<&'a str> {
        self.site_module
    }

    /// The module that `written` names and that the build has nothing of, as far
    /// as `has_module` knows of those not at the source root.
    #[must_use]
    pub fn unknown_module(self, written: &str, has_module: impl Fn(&str) -> bool) -> Option<&str> {
        let module = ModulePath::parse(written)?.module;
        let is_known = self.has_modules
            && (self.site_module == Some(module)
                || repository_root(self.doc_path) == module_root(module)
                || has_module(module));
        (!is_known).then_some(module)
    }

    /// Where `written` starts: the root of a repository, and the path from there,
    /// its `.` and `..` left in it.
    fn start_of(self, written: &str) -> (Cow<'a, str>, PathBuf) {
        if let Some(ModulePath { module, path }) = ModulePath::parse(written) {
            let is_at_root = self.site_module == Some(module);
            let root = if is_at_root {
                String::new()
            } else {
                module_root(module)
            };
            return (Cow::Owned(root), PathBuf::from(path));
        }
        let (root, doc_path) = self
            .doc_path
            .split_at(self.repository_root_of(self.doc_path).len());
        let path = match written.strip_prefix('/') {
            Some(from_root) => PathBuf::from(from_root),
            None => Path::new(doc_path)
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .join(written),
        };
        (Cow::Borrowed(root), path)
    }

    /// Refuses `written` where it names a module and there are none.
    fn check_module(self, written: &str) -> Result<(), RefusedPath> {
        match ModulePath::parse(written) {
            Some(ModulePath { module, .. }) if !self.has_modules => Err(RefusedPath {
                written: written.to_string(),
                path: PathBuf::from(written),
                reason: Refusal::NoModules {
                    module: module.to_string(),
                },
            }),
            _ => Ok(()),
        }
    }

    /// Refuses `path`, what `written` is from the root of a repository, where that
    /// leads into another one by a directory of the build.
    fn check_spelling(self, written: &str, path: &Path) -> Result<(), RefusedPath> {
        let spelling = self
            .has_modules
            .then(|| module_spelling(&path.to_string_lossy(), self.site_module))
            .flatten();
        let Some(spelling) = spelling else {
            return Ok(());
        };
        Err(RefusedPath {
            written: written.to_string(),
            path: path.to_path_buf(),
            reason: Refusal::NamesNoModule { spelling },
        })
    }
}

/// A path an author wrote that no build follows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RefusedPath {
    written: String,
    path: PathBuf,
    reason: Refusal,
}

/// Why a path is not followed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Refusal {
    /// It leads above the source root, where no build reads a file: no label of a
    /// repository names one outside of it.
    ///
    /// One that climbs above the root and comes back (`../docs/a.png`) is such a
    /// path too, since nothing in the project says what its root is called.
    AboveSourceRoot,
    /// It leads into another module by the directory that one has for the build,
    /// which is no name to rely on.
    NamesNoModule {
        /// The path that names the module.
        spelling: String,
    },
    /// It names a module in a project that Bazel does not build.
    NoModules {
        /// The name.
        module: String,
    },
}

impl RefusedPath {
    /// How the [`Self::reason`] starts for a path into another module that does
    /// not name it, which is quoted in front as written.
    pub const NAMES_NO_MODULE: &str = "a path into another module starts with the module's name";

    /// For the file at `path` above the source root, which a file up there, such
    /// as an entity schema, names without climbing itself.
    #[must_use]
    pub fn named_from_above(path: PathBuf) -> Self {
        Self {
            written: path.to_string_lossy().into_owned(),
            path,
            reason: Refusal::AboveSourceRoot,
        }
    }

    /// Whether the path leads above the source root, rather than being spelled
    /// wrong.
    #[must_use]
    pub const fn is_above_source_root(&self) -> bool {
        matches!(self.reason, Refusal::AboveSourceRoot)
    }

    /// Whether the path names a module where there are none.
    #[must_use]
    pub const fn names_unknown_module(&self) -> bool {
        matches!(self.reason, Refusal::NoModules { .. })
    }

    /// Where the path leads from the root of the repository: normalized, and
    /// starting with `..` for one above the source root.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// [`Self::path`], owned.
    #[must_use]
    pub fn into_path(self) -> PathBuf {
        self.path
    }

    /// What is wrong with the path, without the path itself.
    #[must_use]
    pub fn reason(&self) -> String {
        match &self.reason {
            Refusal::AboveSourceRoot => "the path leads above the source root, where no build \
                                         reads a file — have the file below that root and change \
                                         the path"
                .to_string(),
            Refusal::NamesNoModule { spelling } => format!(
                "{} — write '{}'",
                Self::NAMES_NO_MODULE,
                escape_control_characters(spelling)
            ),
            Refusal::NoModules { module } => format!(
                "'{module}' is read as the name of a Bazel module, and no Bazel build is known here"
            ),
        }
    }
}

/// The path as written and what is wrong with it, to follow what it is for:
/// `cannot read {}`, `image {}`.
impl fmt::Display for RefusedPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "'{}': {}",
            escape_control_characters(&self.written),
            self.reason()
        )
    }
}

impl std::error::Error for RefusedPath {}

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

/// The module of the file at `path`, a path from the source root, if that is not
/// the one whose files are at the source root.
#[must_use]
pub fn module_of(path: &str) -> Option<&str> {
    repository_root(path)
        .strip_prefix(EXTERNAL_DIRECTORY)?
        .strip_suffix('/')
}

/// Where the files of `module` are from the source root, if that has the files of
/// another one.
#[must_use]
pub fn module_root(module: &str) -> String {
    format!("{EXTERNAL_DIRECTORY}{module}/")
}

/// Resolves the path of a file that an author wrote into a path from the source
/// root.
///
/// docutils' rule, and the one every file-naming construct in this crate
/// follows: a leading `/` means "from the root of the document's repository"
/// ([`repository_root`]), which is the source root for all but the documents of
/// another module, not "from the filesystem root"; anything else resolves
/// against the directory holding the document. Beyond docutils, a [`ModulePath`]
/// starts from the root of the module it names. `..` components are resolved, so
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
/// Fails for a path that leads above the root of its repository, if only on its
/// way, for one into another module that does not name it, and for one that names a
/// module where there are none.
pub fn resolve_from_document(
    written: &str,
    written_in: WrittenIn<'_>,
) -> Result<PathBuf, RefusedPath> {
    written_in.check_module(written)?;
    let (root, path) = written_in.start_of(written);
    let path = normalize_path(&path);
    let is_above = |path: &Path| path.components().next() == Some(Component::ParentDir);
    let doc_path = &written_in.doc_path[written_in.repository_root_of(written_in.doc_path).len()..];
    let knows_root = written.starts_with('/')
        || ModulePath::parse(written).is_some()
        || !is_above(&normalize_path(Path::new(doc_path)));
    if knows_root && is_above(&path) {
        return Err(RefusedPath {
            written: written.to_string(),
            path,
            reason: Refusal::AboveSourceRoot,
        });
    }
    written_in.check_spelling(written, &path)?;
    Ok(below(&root, path))
}

/// Resolves the name of a document that an author wrote into a path from the
/// source root. It stops climbing at the root of its repository: Sphinx's
/// `docname_join`. A file's path does not stop there, so it is for
/// [`resolve_from_document`].
///
/// # Errors
///
/// Fails for a name in another module that does not name the module, and for one that
/// names a module where there are none.
pub fn resolve_document_name(
    written: &str,
    written_in: WrittenIn<'_>,
) -> Result<PathBuf, RefusedPath> {
    written_in.check_module(written)?;
    let (root, path) = written_in.start_of(written);
    let path = normalize_path(&path)
        .components()
        .filter(|component| *component != Component::ParentDir)
        .collect::<PathBuf>();
    written_in.check_spelling(written, &path)?;
    Ok(below(&root, path))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The document at `doc_path` in a site whose own module has no name.
    fn document(doc_path: &str) -> WrittenIn<'_> {
        WrittenIn::new(doc_path, None)
    }

    #[test]
    fn test_a_file_named_from_above_is_called_by_its_path() {
        // Given / When
        let above = RefusedPath::named_from_above(PathBuf::from("../cfg/a.txt"));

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
            let above = resolve_from_document(written, document(doc_path)).expect_err(written);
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
                resolve_from_document(written, document(doc_path)),
                Ok(PathBuf::from(expected)),
                "{written} in {doc_path}"
            );
        }
    }

    #[test]
    fn test_above_source_root_is_told_on_one_line() {
        // Given
        let above = resolve_from_document("../a\nb", document("index.rst")).expect_err("above");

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
                resolve_document_name(written, document(doc_path)),
                Ok(PathBuf::from(expected)),
                "{written} in {doc_path}"
            );
        }
    }

    #[test]
    fn test_resolve_from_document_is_relative_to_the_documents_directory() {
        // Given / When
        let resolved = resolve_from_document("logo.png", document("guide/intro.rst"));

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("guide/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_treats_a_leading_slash_as_the_source_root() {
        // Given / When — docutils' rule, not the filesystem's
        let resolved = resolve_from_document("/shared/logo.png", document("guide/intro.rst"));

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("shared/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_walks_out_of_the_documents_directory() {
        // Given / When
        let resolved = resolve_from_document("../shared/logo.png", document("guide/intro.rst"));

        // Then
        assert_eq!(resolved, Ok(PathBuf::from("shared/logo.png")));
    }

    #[test]
    fn test_resolve_from_document_handles_a_document_at_the_source_root() {
        // Given a document with no directory component
        let resolved = resolve_from_document("logo.png", document("index.rst"));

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
    fn test_module_of_is_the_name_of_that_directory() {
        assert_eq!(module_of("_external/extdocs/a.rst"), Some("extdocs"));
        assert_eq!(module_of("docs/a.rst"), None);
        assert_eq!(module_root("extdocs"), "_external/extdocs/");
    }

    #[test]
    fn test_a_path_in_a_document_of_another_module_stays_in_its_repository() {
        for (written, expected) in [
            ("b.png", "_external/extdocs/guide/b.png"),
            ("../b.png", "_external/extdocs/b.png"),
            ("/b.png", "_external/extdocs/b.png"),
            ("/img/../b.png", "_external/extdocs/b.png"),
            (
                "/external/+http+logo/b.png",
                "_external/extdocs/external/+http+logo/b.png",
            ),
        ] {
            // Given
            let doc_path = "_external/extdocs/guide/a.rst";

            // When
            let resolved = resolve_from_document(written, document(doc_path));
            let named = resolve_document_name(written, document(doc_path));

            // Then
            assert_eq!(resolved, Ok(PathBuf::from(expected)), "{written}");
            assert_eq!(named, Ok(PathBuf::from(expected)), "{written}");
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
            let above = resolve_from_document(written, document("_external/extdocs/guide/a.rst"));

            // Then
            let above = above.expect_err(written);
            assert!(above.path().starts_with(".."), "{written}");
        }
    }

    #[test]
    fn test_the_name_of_a_document_stops_climbing_at_the_root_of_its_repository() {
        // Given / When
        let named = resolve_document_name("../../../b", document("_external/extdocs/guide/a.rst"));

        // Then
        assert_eq!(named, Ok(PathBuf::from("_external/extdocs/b")));
    }

    #[test]
    fn test_the_root_of_a_repository_has_no_slash_behind_it() {
        // Given / When
        let root = resolve_from_document("/", document("_external/extdocs/a.rst")).unwrap();

        // Then
        assert_eq!(root.to_string_lossy(), "_external/extdocs");
    }

    #[test]
    fn test_a_path_starts_at_the_module_it_names() {
        // Given
        let site_module = ModuleName::new("maindocs").unwrap();
        for (written, doc_path, expected) in [
            ("extdocs:/a/b", "guide/a.rst", "_external/extdocs/a/b"),
            ("extdocs:/a/../b", "guide/a.rst", "_external/extdocs/b"),
            // Itself, as `/b` would
            ("maindocs:/b", "guide/a.rst", "b"),
            (
                "extdocs:/b",
                "_external/extdocs/guide/a.rst",
                "_external/extdocs/b",
            ),
            // The module of the site, which has no directory there
            ("maindocs:/b", "_external/extdocs/guide/a.rst", "b"),
            // A third one
            (
                "other:/b",
                "_external/extdocs/guide/a.rst",
                "_external/other/b",
            ),
        ] {
            let written_in = WrittenIn::new(doc_path, Some(&site_module));

            // When
            let file = resolve_from_document(written, written_in);
            let named = resolve_document_name(written, written_in);

            // Then
            assert_eq!(file, Ok(PathBuf::from(expected)), "{written}");
            assert_eq!(named, Ok(PathBuf::from(expected)), "{written}");
        }
    }

    #[test]
    fn test_a_file_above_the_module_it_names_is_refused() {
        // Given / When
        let file = resolve_from_document("extdocs:/../b.png", document("a.rst"));
        let named = resolve_document_name("extdocs:/../b", document("a.rst"));

        // Then
        assert!(file.expect_err("above").is_above_source_root());
        assert_eq!(named, Ok(PathBuf::from("_external/extdocs/b")));
    }

    #[test]
    fn test_a_directory_of_the_build_names_no_module() {
        // Given
        let site_module = ModuleName::new("maindocs").unwrap();
        for (written, doc_path, spelling) in [
            ("/_external/extdocs/b", "guide/a.rst", "extdocs:/b"),
            ("../_external/extdocs/b", "guide/a.rst", "extdocs:/b"),
            ("/external/extdocs+/b", "guide/a.rst", "extdocs:/b"),
            (
                "/external/_main/b",
                "_external/extdocs/a.rst",
                "maindocs:/b",
            ),
            ("/_external/other/b", "_external/extdocs/a.rst", "other:/b"),
        ] {
            let written_in = WrittenIn::new(doc_path, Some(&site_module));

            // When
            let file = resolve_from_document(written, written_in).expect_err(written);
            let named = resolve_document_name(written, written_in).expect_err(written);

            // Then
            assert_eq!(file, named);
            assert!(!file.is_above_source_root());
            assert_eq!(
                file.to_string(),
                format!(
                    "'{written}': a path into another module starts with the module's name — \
                     write '{spelling}'"
                )
            );
        }
    }

    #[test]
    fn test_a_project_without_a_build_has_directories_and_no_modules() {
        // Given
        let written_in = WrittenIn::without_build("_external/foo/a.rst");
        for (written, expected) in [
            ("b.png", "_external/foo/b.png"),
            ("../b.png", "_external/b.png"),
            ("/b.png", "b.png"),
            ("/external/foo+bar/b.png", "external/foo+bar/b.png"),
            ("/_external/foo/b.png", "_external/foo/b.png"),
        ] {
            // When
            let file = resolve_from_document(written, written_in);
            let named = resolve_document_name(written, written_in);

            // Then
            assert_eq!(file, Ok(PathBuf::from(expected)), "{written}");
            assert_eq!(named, file, "{written}");
        }
        let refused = resolve_from_document("foo:/b.png", written_in).unwrap_err();
        assert!(refused.names_unknown_module());
        assert!(refused.to_string().contains("'foo' is read as the name"));
        assert!(resolve_document_name("foo:/b", written_in).is_err());
        assert_eq!(written_in.unknown_module("foo:/b", |_| true), Some("foo"));
        assert!(written_in.is_near("b.rst"));
        assert!(!document("_external/foo/a.rst").is_near("b.rst"));
    }

    #[test]
    fn test_unknown_module_is_one_the_build_has_nothing_of() {
        // Given
        let site_module = ModuleName::new("maindocs").unwrap();
        let written_in = WrittenIn::new("_external/extdocs/a.rst", Some(&site_module));
        let unknown = |written| written_in.unknown_module(written, |module| module == "other");

        // When / Then
        assert_eq!(unknown("typo:/a"), Some("typo"));
        for known in ["maindocs:/a", "extdocs:/a", "other:/a", "/a", "https:/a"] {
            assert_eq!(unknown(known), None, "{known}");
        }
    }
}
