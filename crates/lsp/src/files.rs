//! How a document open in the editor reads the files its directives name.
//!
//! The parser performs no I/O, so `.. include::`, `.. literalinclude::`,
//! `.. uml::` and a `.. csv-table::`'s `:file:` ask a [`ParseFileLoader`] for their text. This
//! one resolves relative to the file the directive was written in — the same
//! docutils rule the build's loader follows — and then prefers the buffer the
//! editor holds for that file over what is saved: an open buffer is the truth,
//! so a fragment's unsaved edit is what its includers are diagnosed against.
//!
//! It also remembers every file it was asked for, read or not. That is how the
//! server learns which documents include which files — to re-diagnose an
//! includer when a fragment changes — and it keeps each file's text, against
//! which a diagnostic found inside it is placed.
//!
//! A `/`-rooted path resolves against the source root of the document's
//! project, or for a document of another module against the root of its
//! repository, as the build resolves it; a document belonging to no project has
//! none, and such a path is refused rather than resolved against something it
//! is not.
//!
//! No file above the source root is read, as the build reads none. That root is
//! the one the build has: of a Sphinx project that lies in a Bazel workspace, the
//! workspace's.
//!
//! A Bazel library's documents may read only the files its `parse_data`
//! declares, since nothing else reaches the build's parse action. Such a
//! loader refuses any other file — even one open in the editor — so an
//! undeclared `.. include::` fails here as it fails there.
//!
//! A declared file that a Bazel rule generates, or that is another module's, is
//! written by its path in the site but lies under the execution root. It is loaded, and named to the
//! parser, by where it lies, so what is found in it is shown in the file that
//! exists; the paths written *in* it still resolve against the workspace. So
//! do those written in such a document.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rinx_ast::{ModulePath, RefusedPath, SiteModule, unknown_module_message};
use rinx_parser::{LoadedFile, ParseFileLoader};

use crate::documents::DocumentStore;
use crate::project::SourceLimit;

/// What one parse asked its loader for.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FileReads {
    /// Every file a directive named, resolved — including one that could not
    /// be read, since opening or creating it later changes the parse.
    pub paths: BTreeSet<PathBuf>,
    /// Those of [`Self::paths`] the document names to parse their text as part
    /// of itself, read or not, rather than to show it or take data from it.
    pub included: BTreeSet<PathBuf>,
    /// Every file above the workspace that a directive named, by where it is
    /// on the disk. None is read, as the build reads none.
    pub refused: BTreeSet<PathBuf>,
    /// The text of every file that was read, as the parser saw it.
    pub texts: BTreeMap<PathBuf, String>,
}

/// Whether any of `reads` is the file at `path`, or lies under it when `path`
/// is a directory — which is how a deleted or created directory reaches the
/// documents that read a file inside it.
///
/// Paths order component by component, so everything under `path` sorts
/// directly after it, and the first read from `path` on decides.
#[must_use]
pub fn reads_at_or_under(reads: &BTreeSet<PathBuf>, path: &Path) -> bool {
    reads
        .range(path.to_path_buf()..)
        .next()
        .is_some_and(|read| read.starts_with(path))
}

/// The files a Bazel library's documents may read — its `parse_data`.
///
/// A declared directory declares every file in it, as it puts them all in the
/// build's sandbox.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DeclaredReads {
    /// Every declared file or directory, by its absolute path in the
    /// workspace.
    declared: BTreeSet<PathBuf>,
    /// Where each file lies that is no source file of the workspace: those
    /// declared, and the library's own documents, which being here does not
    /// declare.
    relocated: BTreeMap<PathBuf, PathBuf>,
}

impl DeclaredReads {
    /// The files at `declared`; one in `relocated`, or a document of the
    /// library in it, lies where that says.
    #[must_use]
    pub fn new(declared: BTreeSet<PathBuf>, relocated: BTreeMap<PathBuf, PathBuf>) -> Self {
        Self {
            declared,
            relocated,
        }
    }

    /// Where the file named `path` in the workspace lies, or `None` when it
    /// is not declared.
    fn locate(&self, path: &Path) -> Option<PathBuf> {
        let declared = path
            .ancestors()
            .find(|ancestor| self.declared.contains(*ancestor))?;
        Some(match self.relocated.get(declared) {
            Some(location) => rebased(path, declared, location)?,
            None => path.to_path_buf(),
        })
    }

    /// The path in the workspace of the file lying at `location`.
    fn workspace_path_of(&self, location: &Path) -> PathBuf {
        self.relocated
            .iter()
            .find_map(|(path, file)| rebased(location, file, path))
            .unwrap_or_else(|| location.to_path_buf())
    }
}

/// `path` with its prefix `from` replaced by `to`, or `None` when it does not
/// start with `from`.
fn rebased(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(to.components().chain(rest.components()).collect())
}

/// Reads paths relative to the document at an absolute filesystem path,
/// open buffers first and the disk second.
pub struct WorkspaceFiles<'a> {
    document: PathBuf,
    source_root: Option<PathBuf>,
    /// Above which no file is read.
    limit: SourceLimit,
    open: &'a DocumentStore,
    declared: Option<&'a DeclaredReads>,
    /// The module whose files are at the source root.
    site_module: &'a SiteModule,
    reads: RefCell<FileReads>,
}

impl<'a> WorkspaceFiles<'a> {
    /// A loader for the document at `document`, an absolute path, of the
    /// project at `source_root` if it belongs to one, that sees the buffers
    /// in `open`.
    #[must_use]
    pub fn for_document(
        document: &Path,
        source_root: Option<&Path>,
        open: &'a DocumentStore,
    ) -> Self {
        Self {
            document: document.to_path_buf(),
            source_root: source_root.map(Path::to_path_buf),
            limit: SourceLimit::SourceRoot,
            open,
            declared: None,
            site_module: &SiteModule::NoBuild,
            reads: RefCell::default(),
        }
    }

    /// This loader, reading only the files in `declared` when it is given —
    /// a Bazel library's `parse_data`.
    #[must_use]
    pub fn restricted_to(self, declared: Option<&'a DeclaredReads>) -> Self {
        Self { declared, ..self }
    }

    /// This loader, reading the files above the source root too that lie below
    /// `limit`.
    #[must_use]
    pub fn limited_to(self, limit: &SourceLimit) -> Self {
        let limit = limit.clone();
        Self { limit, ..self }
    }

    /// This loader, in a project with the files of `site_module` at its root.
    #[must_use]
    pub fn in_site_of(self, site_module: &'a SiteModule) -> Self {
        Self {
            site_module,
            ..self
        }
    }

    /// Everything this loader was asked for.
    #[must_use]
    pub fn into_reads(self) -> FileReads {
        self.reads.into_inner()
    }

    /// The text of the file at `path`: its open buffer, or else its contents
    /// on disk.
    fn read(&self, path: &Path) -> std::io::Result<String> {
        match self.open.get_by_path(path) {
            Some(buffer) => Ok(buffer.text.clone()),
            None => std::fs::read_to_string(path),
        }
    }
}

/// Where a path written in a document leads.
struct Located {
    /// The file in the workspace.
    written: PathBuf,
    /// Where that file lies, or `None` when the library does not declare it.
    location: Option<PathBuf>,
}

impl WorkspaceFiles<'_> {
    /// The directory from which `path`, written in the file `relative_to`, is
    /// resolved, and that file from there.
    fn start_of(&self, path: &str, relative_to: Option<&str>) -> Result<(PathBuf, String), String> {
        // A directive inside an included fragment resolves against that
        // fragment, whose id is the absolute path this loader returned
        // for it.
        let anchor = relative_to.map_or_else(|| self.document.clone(), PathBuf::from);
        let anchor = rinx_ast::normalize_path(&anchor);
        let anchor = match self.declared {
            Some(declared) => declared.workspace_path_of(&anchor),
            None => anchor,
        };
        if path.starts_with('/') || ModulePath::parse(path).is_some() {
            let Some(root) = &self.source_root else {
                return Err(format!(
                    "cannot read '{path}': the document belongs to no project, so it has no source root"
                ));
            };
            // Of the file, only the repository matters, which is the one at the
            // source root for a file outside of it.
            let anchor = anchor.strip_prefix(root).unwrap_or(Path::new(""));
            return Ok((root.clone(), anchor.to_string_lossy().into_owned()));
        }
        // A file outside of the limit is in no root above which a path could
        // lead.
        let limit = self.limit.directory(self.source_root.as_deref());
        let below = limit.and_then(|root| Some((root, anchor.strip_prefix(root).ok()?)));
        let (from, anchor) = below.unwrap_or((Path::new(""), &anchor));
        Ok((from.to_path_buf(), anchor.to_string_lossy().into_owned()))
    }

    /// The module that `path`, written in the file `relative_to`, names and that the
    /// library declares no file of.
    fn unknown_module<'p>(&self, path: &'p str, relative_to: Option<&str>) -> Option<&'p str> {
        let root = self.source_root.as_deref()?;
        let (_, written_in) = self.start_of(path, relative_to).ok()?;
        self.site_module
            .written_in(&written_in)
            .unknown_module(path, |module| {
                let directory = root.join(rinx_ast::module_root(module));
                self.declared
                    .is_some_and(|declared| reads_at_or_under(&declared.declared, &directory))
            })
    }

    /// Where `path`, written in the file `relative_to`, leads.
    fn locate(&self, path: &str, relative_to: Option<&str>) -> Result<Located, String> {
        let (from, written_in) = self.start_of(path, relative_to)?;
        let written_in = self.site_module.written_in(&written_in);
        let resolved = match rinx_ast::resolve_from_document(path, written_in) {
            Ok(resolved) => {
                let resolved = from.join(resolved);
                // A schema may lie above the limit, and name its neighbours.
                let limit = self.limit.directory(self.source_root.as_deref());
                let is_above = limit.is_some_and(|limit| !resolved.starts_with(limit));
                if self.declared.is_none() && is_above {
                    self.reads.borrow_mut().refused.insert(resolved.clone());
                    let above = RefusedPath::named_from_above(resolved);
                    return Err(format!("cannot read {above}"));
                }
                resolved
            }
            Err(refused) if !refused.is_above_source_root() => {
                return Err(format!("cannot read {refused}"));
            }
            // From the source root, a path may still stay below the limit.
            Err(above) => self.limit.file_at(above.path(), &from).ok_or_else(|| {
                let file = rinx_ast::normalize_path(&from.join(above.path()));
                self.reads.borrow_mut().refused.insert(file);
                format!("cannot read {above}")
            })?,
        };
        let location = match self.declared {
            // The document itself is always in its parse action's sandbox.
            Some(declared) if resolved == declared.workspace_path_of(&self.document) => {
                Some(self.document.clone())
            }
            Some(declared) => declared.locate(&resolved),
            None => Some(resolved.clone()),
        };
        Ok(Located {
            written: resolved,
            location,
        })
    }
}

impl ParseFileLoader for WorkspaceFiles<'_> {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let Located {
            written: resolved,
            location,
        } = self.locate(path, relative_to)?;
        // One in a module is called as its author does.
        let written = match ModulePath::parse(path) {
            Some(_) => path.into(),
            None => resolved.to_string_lossy(),
        };
        let Some(location) = location else {
            let mut message = format!(
                "cannot read '{written}': it is not in the library's parse_data attribute, so it \
                 does not reach the build's parse action"
            );
            if let Some(module) = self.unknown_module(path, relative_to) {
                let _ = write!(
                    message,
                    "; {}",
                    unknown_module_message(module, "parse_data")
                );
            }
            self.reads.borrow_mut().paths.insert(resolved);
            return Err(message);
        };
        let read = self.read(&location);
        let mut reads = self.reads.borrow_mut();
        reads.paths.insert(location.clone());
        let text = read.map_err(|error| {
            if location != resolved && error.kind() == ErrorKind::NotFound {
                format!(
                    "cannot read '{written}': Bazel generates or fetches it, and it is not there yet \
                     — build the library to create it"
                )
            } else {
                format!("cannot read '{written}': {error}")
            }
        })?;
        let id = location.to_string_lossy().into_owned();
        // Lines are counted as the editor counts them, so a position inside
        // the file lands on the line the editor shows.
        let text = rinx_parser::source_text(&text).into_owned();
        reads.texts.insert(location, text.clone());
        Ok(LoadedFile { id, text })
    }

    fn note_included(&self, path: &str, relative_to: Option<&str>) {
        if let Ok(Located { written, location }) = self.locate(path, relative_to) {
            let file = location.unwrap_or(written);
            let mut reads = self.reads.borrow_mut();
            reads.paths.insert(file.clone());
            reads.included.insert(file);
        }
    }

    fn document_id(&self) -> Option<String> {
        let resolved = rinx_ast::normalize_path(&self.document);
        Some(resolved.to_string_lossy().into_owned())
    }

    fn project_path(&self, id: &str) -> String {
        self.declared.map_or_else(
            || id.to_string(),
            |declared| {
                let path = declared.workspace_path_of(Path::new(id));
                path.to_string_lossy().into_owned()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::ModuleName;

    /// A scratch directory holding `files`.
    fn temp_directory(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rinx_lsp_files_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        for (relative, contents) in files {
            let target = dir.join(relative);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).expect("create temp subdir");
            }
            std::fs::write(target, contents).expect("write temp file");
        }
        dir
    }

    /// `files` declared, each lying in the workspace.
    fn declaring(files: &[PathBuf]) -> DeclaredReads {
        DeclaredReads::new(files.iter().cloned().collect(), BTreeMap::new())
    }

    /// `name` in `dir` declared, and generated at `out/<name>`.
    fn generating(dir: &Path, names: &[&str]) -> DeclaredReads {
        DeclaredReads::new(
            names.iter().map(|name| dir.join(name)).collect(),
            names
                .iter()
                .map(|name| (dir.join(name), dir.join("out").join(name)))
                .collect(),
        )
    }

    #[test]
    fn test_note_included_records_a_file_read_or_not_apart_from_one_that_is_shown() {
        // Given
        let dir = temp_directory("included", &[("a.rst", ""), ("shown.rst", "")]);
        let open = DocumentStore::default();
        let declared = declaring(&[dir.join("a.rst"), dir.join("shown.rst")]);
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        assert!(loader.load("shown.rst", None).is_ok());
        for included in ["a.rst", "undeclared.rst", "/rooted.rst"] {
            loader.note_included(included, None);
        }

        // Then — a path that leads nowhere names no file
        let reads = loader.into_reads();
        let included = BTreeSet::from(["a.rst", "undeclared.rst"].map(|file| dir.join(file)));
        assert_eq!(reads.included, included);
        assert_eq!(
            reads.paths,
            &included | &BTreeSet::from([dir.join("shown.rst")])
        );
    }

    #[test]
    fn test_load_reads_a_generated_file_where_it_lies() {
        // Given a generated fragment naming a generated file and a source one
        let dir = temp_directory(
            "generated",
            &[
                ("out/gen/part.rst", "Part.\n"),
                ("out/gen/rows.csv", "a\n"),
                ("gen/source.csv", "b\n"),
            ],
        );
        let open = DocumentStore::default();
        let mut declared = generating(&dir, &["gen/part.rst", "gen/rows.csv"]);
        declared.declared.insert(dir.join("gen/source.csv"));
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        let part = loader.load("gen/part.rst", None).expect("the fragment");
        let rows = loader
            .load("rows.csv", Some(&part.id))
            .expect("generated beside it");
        let source = loader
            .load("source.csv", Some(&part.id))
            .expect("a source file beside it");

        // Then — each is named by the file that exists
        assert_eq!(part.id, dir.join("out/gen/part.rst").to_string_lossy());
        assert_eq!(rows.text, "a\n");
        assert_eq!(source.id, dir.join("gen/source.csv").to_string_lossy());
        assert_eq!(
            loader.into_reads().paths,
            BTreeSet::from([
                dir.join("gen/source.csv"),
                dir.join("out/gen/part.rst"),
                dir.join("out/gen/rows.csv"),
            ])
        );
    }

    #[test]
    fn test_project_path_of_a_generated_file_is_its_path_in_the_workspace() {
        // Given
        let dir = temp_directory("project_path", &[]);
        let open = DocumentStore::default();
        let declared = generating(&dir, &["gen/part.md"]);
        let loader = WorkspaceFiles::for_document(&dir.join("index.md"), None, &open);
        let generated = dir.join("out/gen/part.md").to_string_lossy().into_owned();

        // When
        let of_a_folder = loader.project_path(&generated);
        let of_a_library = loader
            .restricted_to(Some(&declared))
            .project_path(&generated);

        // Then
        assert_eq!(of_a_folder, generated);
        assert_eq!(of_a_library, dir.join("gen/part.md").to_string_lossy());
    }

    #[test]
    fn test_a_generated_document_reads_beside_its_path_in_the_workspace() {
        // Given a generated document, which no `parse_data` declares, and a
        // source file declared beside its path in the workspace
        let dir = temp_directory(
            "generated_document",
            &[
                ("out/gen/index.rst", "Made.\n"),
                ("gen/part.rst", "Part.\n"),
            ],
        );
        let open = DocumentStore::default();
        let declared = DeclaredReads::new(
            BTreeSet::from([dir.join("gen/part.rst")]),
            BTreeMap::from([(dir.join("gen/index.rst"), dir.join("out/gen/index.rst"))]),
        );
        let document = dir.join("out/gen/index.rst");
        let loader =
            WorkspaceFiles::for_document(&document, None, &open).restricted_to(Some(&declared));
        let sibling = dir.join("gen/sibling.rst");
        let other =
            WorkspaceFiles::for_document(&sibling, None, &open).restricted_to(Some(&declared));

        // When
        let part = loader.load("part.rst", None).expect("the source file");
        let itself = loader.load("index.rst", None).expect("the document");
        let from_another = other.load("index.rst", None);

        // Then
        assert_eq!(part.text, "Part.\n");
        assert_eq!(Some(itself.id), loader.document_id());
        assert!(from_another.is_err(), "a document is not parse data");
    }

    #[test]
    fn test_a_path_in_a_document_of_another_module_starts_in_its_repository() {
        // Given the document `guide/a.rst` of `extdocs`, and the main
        // repository with a file of the same name as one there
        let root = temp_directory(
            "another_module",
            &[
                ("external/extdocs+/guide/a.rst", ""),
                ("external/extdocs+/part.rst", "theirs"),
                ("part.rst", "ours"),
            ],
        );
        let repository = root.join("external/extdocs+");
        let in_site = root.join("_external/extdocs");
        let declared = DeclaredReads::new(
            BTreeSet::from([in_site.join("part.rst")]),
            ["guide/a.rst", "part.rst"]
                .map(|path| (in_site.join(path), repository.join(path)))
                .into(),
        );
        let open = DocumentStore::default();
        let files =
            WorkspaceFiles::for_document(&repository.join("guide/a.rst"), Some(&root), &open)
                .in_site_of(&SiteModule::Unnamed)
                .restricted_to(Some(&declared));

        // When / Then
        for path in ["/part.rst", "../part.rst"] {
            let loaded = files.load(path, None).unwrap();
            assert_eq!(loaded.text, "theirs", "{path}");
            assert_eq!(loaded.id, repository.join("part.rst").to_string_lossy());
        }
        for path in ["/../part.rst", "../../part.rst", "../../../part.rst"] {
            let error = files.load(path, None).err().expect(path);
            assert!(error.contains("above the source root"), "{error}");
        }
    }

    #[test]
    fn test_a_path_into_another_module_is_followed_to_its_repository() {
        // Given
        let files = [("external/extdocs+/a.rst", "theirs"), ("index.rst", "")];
        let root = temp_directory("into_a_module", &files);
        let in_site = root.join("_external/extdocs/a.rst");
        let location = root.join("external/extdocs+/a.rst");
        let declared = DeclaredReads::new(
            BTreeSet::from([in_site.clone()]),
            BTreeMap::from([(in_site, location.clone())]),
        );
        let (open, own) = (
            DocumentStore::default(),
            SiteModule::from(ModuleName::new("maindocs").ok()),
        );
        let files = WorkspaceFiles::for_document(&root.join("index.rst"), Some(&root), &open)
            .in_site_of(&own)
            .restricted_to(Some(&declared));
        let refused = |path: &str| files.load(path, None).err().expect(path);

        // When
        let loaded = files.load("extdocs:/a.rst", None).unwrap();

        // Then
        assert_eq!(loaded.text, "theirs");
        assert_eq!(loaded.id, location.to_string_lossy());
        let undeclared = refused("extdocs:/b.rst");
        assert!(undeclared.starts_with("cannot read 'extdocs:/b.rst': it is not in"));
        assert!(
            !undeclared.contains("no parse_data of a module"),
            "{undeclared}"
        );
        assert!(refused("typo:/a.rst").contains("no parse_data of a module 'typo'"));
        assert!(refused("/external/extdocs+/a.rst").ends_with("write 'extdocs:/a.rst'"));
    }

    #[test]
    fn test_a_path_above_the_source_root_is_refused() {
        // Given — a file above the project, and its namesake below
        let dir = temp_directory(
            "above",
            &[("a.txt", "Above.\n"), ("docs/a.txt", "Below.\n")],
        );
        let (open, root) = (DocumentStore::default(), dir.join("docs"));
        let declared = declaring(&[root.join("a.txt"), dir.join("a.txt")]);
        let document = root.join("index.rst");
        let fragment = root.join("parts/b.rst");

        for (path, relative_to, declared) in [
            ("../a.txt", None, None),
            ("../a.txt", None, Some(&declared)),
            ("/../a.txt", None, None),
            ("../docs/../a.txt", None, None),
            ("../../a.txt", fragment.to_str(), None),
        ] {
            // When
            let loader =
                WorkspaceFiles::for_document(&document, Some(&root), &open).restricted_to(declared);
            let message = loader.load(path, relative_to).err().expect("no file");

            // Then
            assert!(
                message.starts_with(&format!("cannot read '{path}': the path leads above")),
                "{message}"
            );
            let reads = loader.into_reads();
            assert_eq!(reads.refused, BTreeSet::from([dir.join("a.txt")]));
            assert!(reads.paths.is_empty());
        }
    }

    #[test]
    fn test_a_path_above_the_source_root_is_read_within_the_workspace() {
        // Given — a Sphinx project in a folder of a Bazel workspace
        let dir = temp_directory("in_workspace", &[("w/a.txt", "A.\n"), ("b.txt", "B.\n")]);
        let open = DocumentStore::default();
        let (workspace, root) = (dir.join("w"), dir.join("w/docs"));
        let loader = WorkspaceFiles::for_document(&root.join("index.rst"), Some(&root), &open)
            .limited_to(&SourceLimit::Directory(workspace));

        // When / Then
        for path in ["../a.txt", "/../a.txt", "../docs/../a.txt"] {
            assert_eq!(loader.load(path, None).expect("the file").text, "A.\n");
        }
        for path in ["../../b.txt", "/../../b.txt", "../../w/a.txt"] {
            assert!(loader.load(path, None).is_err(), "{path}");
        }
    }

    #[test]
    fn test_a_schema_above_the_limit_names_no_neighbour() {
        // Given — a schema above the project, and one in it
        let dir = temp_directory("schema_above", &[("n.json", "{}"), ("p/n.json", "{}")]);
        let open = DocumentStore::default();
        let root = dir.join("p");
        let named_in = |schema: &str| {
            let loader = WorkspaceFiles::for_document(&root.join("i.rst"), Some(&root), &open);
            let schema = root.join(schema).to_string_lossy().into_owned();
            let found = loader.load("n.json", Some(&schema));
            (found, loader.into_reads().refused)
        };

        // When
        let (above, refused) = named_in("../schema.toml");
        let (beside, _) = named_in("schema.toml");

        // Then
        assert!(above.is_err_and(|message| message.contains("the path leads above")));
        assert_eq!(refused, BTreeSet::from([dir.join("n.json")]));
        assert!(beside.is_ok());
    }

    #[test]
    fn test_a_document_of_no_project_reads_what_is_on_the_disk() {
        // Given
        let dir = temp_directory("no_project", &[("a.txt", "A.\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("docs/index.rst"), None, &open);

        // When / Then
        assert_eq!(
            loader.load("../a.txt", None).expect("the file").text,
            "A.\n"
        );
    }

    #[test]
    fn test_a_document_reads_itself_undeclared() {
        // Given
        let dir = temp_directory("itself", &[("index.rst", "Text.\n")]);
        let open = DocumentStore::default();
        let declared = DeclaredReads::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        let itself = loader.load("index.rst", None).expect("the document");

        // Then
        assert_eq!(itself.text, "Text.\n");
    }

    #[test]
    fn test_load_says_that_a_generated_file_is_not_built_yet() {
        // Given
        let dir = temp_directory("not_built", &[]);
        let open = DocumentStore::default();
        let declared = generating(&dir, &["data.csv"]);
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        let error = loader.load("data.csv", None).err().expect("an error");

        // Then — and building it later changes the parse
        assert!(error.contains("not there yet"), "{error}");
        assert!(!error.contains("parse_data"), "{error}");
        assert!(
            loader
                .into_reads()
                .paths
                .contains(&dir.join("out/data.csv"))
        );
    }

    #[test]
    fn test_locate_finds_a_file_in_a_declared_directory() {
        // Given a source directory and a generated one
        let mut declared = generating(Path::new("/work"), &["made"]);
        declared.declared.insert(PathBuf::from("/work/data"));

        // When / Then
        for (path, location) in [
            ("/work/data/a.csv", Some("/work/data/a.csv")),
            ("/work/made/x/a.csv", Some("/work/out/made/x/a.csv")),
            ("/work/database/a.csv", None),
        ] {
            assert_eq!(
                declared.locate(Path::new(path)),
                location.map(PathBuf::from),
                "{path}"
            );
        }
    }

    #[test]
    fn test_workspace_path_of_is_the_reverse_of_locate() {
        // Given
        let declared = generating(Path::new("/work"), &["made"]);

        // When / Then
        for (location, path) in [
            ("/work/out/made", "/work/made"),
            ("/work/out/made/a.rst", "/work/made/a.rst"),
            ("/work/other.rst", "/work/other.rst"),
        ] {
            let found = declared.workspace_path_of(Path::new(location));
            assert_eq!(found.to_string_lossy(), path);
        }
    }

    #[test]
    fn test_reads_at_or_under_finds_a_file_and_a_directory_holding_one() {
        // Given
        let reads: BTreeSet<PathBuf> = ["/docs/_shared/note.rst", "/docs/data.csv"]
            .into_iter()
            .map(PathBuf::from)
            .collect();

        // When / Then
        assert!(reads_at_or_under(&reads, Path::new("/docs/data.csv")));
        assert!(reads_at_or_under(&reads, Path::new("/docs/_shared")));
        assert!(!reads_at_or_under(
            &reads,
            Path::new("/docs/_shared/other.rst")
        ));
        assert!(!reads_at_or_under(&reads, Path::new("/docs/_share")));
        assert!(!reads_at_or_under(&reads, Path::new("/elsewhere")));
    }

    #[test]
    fn test_document_id_is_the_id_a_file_naming_the_document_loads_under() {
        // Given
        let dir = temp_directory("document_id", &[("index.rst", "Text.\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let file = loader.load("index.rst", None).expect("read the file");

        // Then
        assert_eq!(loader.document_id(), Some(file.id));
    }

    #[test]
    fn test_load_reads_a_file_beside_the_document() {
        // Given
        let dir = temp_directory("beside", &[("data.csv", "a, b\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let file = loader.load("data.csv", None).expect("read the file");

        // Then
        assert_eq!(file.text, "a, b\n");
        assert_eq!(file.id, dir.join("data.csv").to_string_lossy());
    }

    #[test]
    fn test_load_resolves_against_the_including_fragment() {
        // Given
        let dir = temp_directory("fragment", &[("shared/rows.csv", "x\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);
        let fragment = dir.join("shared/part.rst");

        // When
        let file = loader
            .load("rows.csv", Some(&fragment.to_string_lossy()))
            .expect("read the file");

        // Then
        assert_eq!(file.text, "x\n");
    }

    #[test]
    fn test_load_reads_a_declared_file() {
        // Given
        let dir = temp_directory("declared", &[("data.csv", "a\n")]);
        let open = DocumentStore::default();
        let declared = declaring(&[dir.join("data.csv")]);
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        let file = loader.load("data.csv", None).expect("read the file");

        // Then
        assert_eq!(file.text, "a\n");
    }

    #[test]
    fn test_load_refuses_an_undeclared_file_and_records_it() {
        // Given — the file exists, but the library does not declare it
        let dir = temp_directory("undeclared", &[("data.csv", "a\n")]);
        let open = DocumentStore::default();
        let declared = DeclaredReads::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When
        let Err(error) = loader.load("data.csv", None) else {
            panic!("an undeclared file was read");
        };

        // Then — refused by name, and still recorded, since declaring it
        // changes the parse
        assert!(error.contains("parse_data"), "{error}");
        let reads = loader.into_reads();
        assert!(reads.paths.contains(&dir.join("data.csv")));
        assert!(reads.texts.is_empty());
    }

    #[test]
    fn test_load_refuses_an_undeclared_file_even_when_it_is_open() {
        // Given — the editor holds the file, which the build still would not see
        let dir = temp_directory("undeclared_open", &[]);
        let mut open = DocumentStore::default();
        open.open(
            crate::uri::file_uri(&dir.join("part.rst")).expect("a file URI"),
            1,
            "Part.\n".to_string(),
        );
        let declared = DeclaredReads::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open)
            .restricted_to(Some(&declared));

        // When / Then
        assert!(loader.load("part.rst", None).is_err());
    }

    #[test]
    fn test_load_reports_a_missing_file() {
        // Given
        let dir = temp_directory("missing", &[]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let Err(error) = loader.load("absent.csv", None) else {
            panic!("a missing file must not load");
        };

        // Then
        assert!(error.contains("absent.csv"), "{error}");
    }

    #[test]
    fn test_load_prefers_an_open_buffer_over_the_disk() {
        // Given a fragment saved with one text and open with another
        let dir = temp_directory("buffer", &[("part.rst", "saved\n")]);
        let mut open = DocumentStore::default();
        let part = dir.join("part.rst");
        let uri = crate::uri::file_uri(&part).expect("an absolute path");
        open.open(uri, 2, "unsaved\r\n".to_string());
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let file = loader.load("part.rst", None).expect("read the buffer");

        // Then — with the editor's line endings normalized as the document's are
        assert_eq!(file.text, "unsaved\n");
    }

    #[test]
    fn test_load_records_what_it_read_and_what_it_could_not() {
        // Given
        let dir = temp_directory("reads", &[("data.csv", "a\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let _ = loader.load("data.csv", None);
        let _ = loader.load("absent.rst", None);
        let reads = loader.into_reads();

        // Then
        assert_eq!(
            reads.paths,
            BTreeSet::from([dir.join("absent.rst"), dir.join("data.csv")])
        );
        assert_eq!(
            reads.texts,
            BTreeMap::from([(dir.join("data.csv"), "a\n".to_string())])
        );
    }

    #[test]
    fn test_load_refuses_a_source_root_path_outside_every_project() {
        // Given
        let dir = temp_directory("rooted", &[]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("index.rst"), None, &open);

        // When
        let Err(error) = loader.load("/shared/data.csv", None) else {
            panic!("a rooted path must not load");
        };

        // Then
        assert!(error.contains("source root"), "{error}");
    }

    #[test]
    fn test_load_reads_a_source_root_path_from_the_projects_root() {
        // Given a document in a subdirectory of its project
        let dir = temp_directory("rooted_project", &[("shared/data.csv", "a\n")]);
        let open = DocumentStore::default();
        let loader = WorkspaceFiles::for_document(&dir.join("guide/index.rst"), Some(&dir), &open);

        // When
        let file = loader.load("/shared/data.csv", None).expect("loads");

        // Then
        assert_eq!(file.text, "a\n");
        assert_eq!(file.id, dir.join("shared/data.csv").to_string_lossy());
    }
}
