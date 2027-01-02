//! The filesystem side of every file a directive reads while parsing.
//!
//! `rinx_parser` performs no I/O of its own, so it asks for a file's
//! contents through a [`parser::ParseFileLoader`]. This is the implementation
//! the CLI supplies: paths resolve against the directory of the file the
//! directive was written in — the document itself, or, for a directive inside
//! an included fragment, that fragment — exactly as docutils resolves them.
//!
//! Under Bazel that directory is inside the action's sandbox, so the file is
//! only there if it was declared — `rinx_library`'s `parse_data`
//! attribute is what puts it in the parse action's inputs. One a Bazel rule
//! generated lies below `bazel-out/` instead, where [`RelocatedFiles`] finds
//! it; it is named by its project path all the same, in the `.ast` and in what
//! it includes itself.
//!
//! An unreadable file is recorded as well as diagnosed, because the parser
//! itself is deliberately error-resilient: it degrades the directive and
//! carries on, which is right for the language server but would otherwise let a
//! build silently ship a page with a whole table or section missing.
//! [`DocumentRelativeFiles::failures`] is what lets the `parse` subcommand
//! turn that into a failed build, the same way a missing diagram image does.

use rinx_ast::{ModuleName, ModulePath, RefusedPath, WrittenIn, unknown_module_message};
use rinx_parser::{self as parser, LoadedFile, ParseFileLoader};
use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::Path;

use super::relocated_files::RelocatedFiles;

/// Reads paths relative to the file the directive was written in, remembering
/// the ones it could not read.
pub(super) struct DocumentRelativeFiles {
    /// The document being parsed, as a source-root-relative path. Every
    /// resolution is anchored here or at a file reached from here, so ids come
    /// out source-root-relative too — the same key `AssetUri::resolve` and the
    /// asset embedder produce.
    doc_path: String,
    /// The files a rule generated, and those of another module.
    relocated: RelocatedFiles,
    /// The module whose files are at the source root.
    site_module: Option<ModuleName>,
    /// `RefCell` because [`ParseFileLoader::load`] takes `&self` — the parser
    /// only ever borrows the loader immutably, and a parse is single-threaded.
    failures: RefCell<Vec<String>>,
}

impl DocumentRelativeFiles {
    /// Builds a loader for the document at `doc_path`, reading what a rule
    /// generated where `relocated` finds it.
    pub(super) fn for_document(doc_path: &str, relocated: RelocatedFiles) -> Self {
        Self {
            doc_path: doc_path.to_string(),
            relocated,
            site_module: None,
            failures: RefCell::new(Vec::new()),
        }
    }

    /// This loader, in a project with the files of `site_module` at its root.
    pub(super) fn in_site_of(self, site_module: Option<ModuleName>) -> Self {
        Self {
            site_module,
            ..self
        }
    }

    /// The module whose files are at the source root, where that has a name.
    pub(super) const fn site_module(&self) -> Option<&ModuleName> {
        self.site_module.as_ref()
    }

    /// The messages for every file this loader could not read, in the order
    /// they were requested. Empty when every read succeeded.
    pub(super) fn failures(&self) -> Vec<String> {
        self.failures.borrow().clone()
    }
}

impl ParseFileLoader for DocumentRelativeFiles {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        // A directive inside an included fragment resolves against *that*
        // fragment, so a fragment can name its neighbours without knowing
        // which document pulled it in.
        let anchor = relative_to.unwrap_or(&self.doc_path);
        let written_in = WrittenIn::new(anchor, self.site_module.as_ref());
        let resolved = rinx_ast::resolve_from_document(path, written_in).and_then(|resolved| {
            // A schema may lie above the source root, and name its neighbours.
            let is_above = resolved.starts_with("..")
                && !rinx_ast::normalize_path(Path::new(&self.doc_path)).starts_with("..");
            if is_above {
                return Err(RefusedPath::named_from_above(resolved));
            }
            Ok(resolved)
        });
        let resolved = resolved.map_err(|above| {
            let message = format!("cannot read {above}");
            self.failures.borrow_mut().push(message.clone());
            message
        })?;
        let id = resolved.to_string_lossy().into_owned();
        match std::fs::read_to_string(self.relocated.locate(&resolved)) {
            Ok(text) => Ok(LoadedFile { id, text }),
            Err(error) => {
                // One in a module is called as its author does.
                let is_in_module = ModulePath::parse(path).is_some();
                let named = if is_in_module { path } else { &id };
                let mut message = format!("cannot read '{named}': {error}");
                // A file that is there but unreadable was declared.
                if error.kind() == ErrorKind::NotFound {
                    message.push_str(&start_in_an_included_file(path, relative_to));
                    message.push_str(
                        " — if this is a Bazel build, add the file to the library's parse_data \
                         attribute so it reaches the parse action",
                    );
                    let has_module = |module: &str| self.relocated.has_module(module);
                    if let Some(module) = written_in.unknown_module(path, has_module) {
                        let _ = write!(
                            message,
                            "; {}",
                            unknown_module_message(module, "parse_data")
                        );
                    }
                }
                self.failures.borrow_mut().push(message.clone());
                Err(message)
            }
        }
    }

    fn document_id(&self) -> Option<String> {
        let resolved = rinx_ast::normalize_path(Path::new(&self.doc_path));
        Some(resolved.to_string_lossy().into_owned())
    }
}

/// What to say of `path`, which names no file, when the included file
/// `written_in` names it: its author may expect it to start beside the page, as
/// it does in MyST-Parser. Empty for a path of the page itself, and for one from
/// the root of a repository.
fn start_in_an_included_file(path: &str, written_in: Option<&str>) -> String {
    match written_in {
        Some(file) if !path.starts_with('/') && ModulePath::parse(path).is_none() => {
            format!("; '{path}' is looked for in the folder of '{file}', which names it")
        }
        _ => String::new(),
    }
}

/// A [`parser::ParseCtx`] for a document that can read the files it names.
pub(super) fn parse_ctx(
    default_domain: rinx_ast::Domain,
    files: &DocumentRelativeFiles,
) -> parser::ParseCtx<'_> {
    parser::ParseCtx::new(default_domain, files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;
    use std::path::PathBuf;

    /// A scratch directory holding `files`, plus the source-root-relative
    /// document path to resolve against it.
    fn temp_document(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rinx_parse_files_{name}"));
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

    #[test]
    fn test_document_id_is_the_id_a_file_naming_the_document_loads_under() {
        // Given a document path written with a detour
        let dir = temp_document("document_id", &[("guide/index.rst", "Text.\n")]);
        let doc_path = dir.join("guide/../guide/index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When
        let file = loader.load("index.rst", None).expect("read the file");

        // Then
        assert_eq!(loader.document_id(), Some(file.id));
    }

    #[test]
    fn test_load_follows_a_path_into_another_module() {
        // Given a document of `maindocs`, and a file of `extdocs`
        let dir = temp_document("module", &[("theirs.txt", "Theirs.\n")]);
        let theirs = dir.join("theirs.txt").to_string_lossy().into_owned();
        let args = ["--parse-file", "_external/extdocs/a.txt", &theirs].map(str::to_string);
        let relocated = RelocatedFiles::from_args(&args, "--parse-file").unwrap();
        let loader = DocumentRelativeFiles::for_document("guide/index.rst", relocated)
            .in_site_of(Some(ModuleName::new("maindocs").unwrap()));
        let refused = |path: &str| loader.load(path, None).err().expect(path);

        // When
        let file = loader.load("extdocs:/a.txt", None).expect("read the file");

        // Then
        assert_eq!(file.text, "Theirs.\n");
        assert_eq!(file.id, "_external/extdocs/a.txt");
        let missing = refused("extdocs:/b.txt");
        assert!(missing.starts_with("cannot read 'extdocs:/b.txt': "));
        assert!(!missing.contains("no parse_data of a module"), "{missing}");
        assert!(refused("typo:/a.txt").contains("no parse_data of a module 'typo'"));
        assert!(!refused("maindocs:/none.txt").contains("no parse_data of a module"));
        for old in ["/external/extdocs+/a.txt", "/_external/extdocs/a.txt"] {
            assert!(refused(old).ends_with("write 'extdocs:/a.txt'"), "{old}");
        }
    }

    #[test]
    fn test_load_starts_a_path_from_the_root_in_the_repository_of_the_included_file() {
        // Given
        let dir = temp_document("rooted_in_module", &[("theirs.txt", "Theirs.\n")]);
        let theirs = dir.join("theirs.txt").to_string_lossy().into_owned();
        let args = ["--parse-file", "_external/extdocs/a.txt", &theirs].map(str::to_string);
        let relocated = RelocatedFiles::from_args(&args, "--parse-file").unwrap();
        let loader = DocumentRelativeFiles::for_document("index.rst", relocated);

        // When
        let file = loader.load("/a.txt", Some("_external/extdocs/b/c.txt"));

        // Then
        assert_eq!(file.unwrap().text, "Theirs.\n");
        assert!(loader.load("/a.txt", None).is_err());
    }

    #[test]
    fn test_load_reads_a_file_beside_the_document() {
        // Given
        let dir = temp_document("read", &[("fruits.csv", "Apple, Red\n")]);
        let doc_path = dir.join("index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When
        let fragment = loader.load("fruits.csv", None).expect("read the file");

        // Then
        assert_eq!(fragment.text, "Apple, Red\n");
    }

    #[test]
    fn test_load_returns_the_resolved_path_as_the_id() {
        // Given
        let dir = temp_document("id", &[("shared/params.rst", "text\n")]);
        let doc_path = dir.join("guide/index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When — written relative to the document's own directory
        let fragment = loader
            .load("../shared/params.rst", None)
            .expect("read the file");

        // Then — `..` is resolved, so two spellings of one file share an id
        assert_eq!(
            fragment.id,
            dir.join("shared/params.rst").to_string_lossy().into_owned()
        );
    }

    #[test]
    fn test_load_resolves_a_nested_path_against_the_including_file() {
        // Given a fragment that names a neighbour of its own
        let dir = temp_document(
            "nested",
            &[
                ("shared/params.rst", "outer\n"),
                ("shared/detail.rst", "inner\n"),
            ],
        );
        let doc_path = dir.join("guide/index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );
        let outer = loader
            .load("../shared/params.rst", None)
            .expect("read the outer fragment");

        // When the fragment's own `.. include:: detail.rst` is resolved
        let inner = loader
            .load("detail.rst", Some(&outer.id))
            .expect("read the inner fragment");

        // Then — relative to the fragment, not to the document that pulled it
        assert_eq!(inner.text, "inner\n");
    }

    #[test]
    fn test_load_treats_a_leading_slash_as_the_source_root() {
        // Given — docutils' rule: `/` is the source root, not the filesystem's
        let dir = temp_document("rooted", &[("shared/params.rst", "text\n")]);
        let doc_path = dir.join("guide/index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When — the "source root" here is the temp dir's own root prefix
        let written = format!("/{}", dir.join("shared/params.rst").display());
        let fragment = loader.load(&written, None).expect("read the file");

        // Then
        assert_eq!(fragment.text, "text\n");
    }

    #[test]
    fn test_load_refuses_a_path_above_the_source_root() {
        // Given — `Cargo.toml` is there, where the climb would end
        let loader = || DocumentRelativeFiles::for_document("index.rst", RelocatedFiles::default());

        // When / Then — in the document, and in a file it includes
        for (path, written_in) in [
            ("../Cargo.toml", None),
            ("/../Cargo.toml", None),
            ("../../Cargo.toml", Some("shared/part.rst")),
        ] {
            let loader = loader();
            let message = loader.load(path, written_in).err().expect("no file");
            assert!(
                message.starts_with(&format!("cannot read '{path}': the path leads above")),
                "{message}"
            );
            assert_eq!(loader.failures(), [message]);
        }
    }

    #[test]
    fn test_load_reads_beside_a_document_outside_of_the_working_directory() {
        // Given — a document named by a path that starts with `..`
        let loader =
            DocumentRelativeFiles::for_document("../worker/index.rst", RelocatedFiles::default());

        // When
        let file = loader.load("Cargo.toml", None).expect("read the file");

        // Then
        assert_eq!(file.id, "../worker/Cargo.toml");
        assert_eq!(loader.document_id().as_deref(), Some("../worker/index.rst"));
    }

    #[test]
    fn test_load_reports_a_missing_file_with_the_bazel_hint() {
        // Given
        let loader =
            DocumentRelativeFiles::for_document("docs/index.rst", RelocatedFiles::default());

        // When
        let result = loader.load("nowhere.csv", None);

        // Then
        let message = result.err().expect("a missing file must be an error");
        assert!(message.contains("docs/nowhere.csv"), "{message}");
        assert!(message.contains("parse_data"), "{message}");
    }

    #[test]
    fn test_load_says_where_a_path_in_an_included_file_starts() {
        // Given
        let loader =
            DocumentRelativeFiles::for_document("docs/index.md", RelocatedFiles::default());

        // When
        let message = loader
            .load("inc/more.md", Some("docs/inc/part.md"))
            .err()
            .expect("an error");

        // Then
        assert!(message.starts_with("cannot read 'docs/inc/inc/more.md': "));
        let start = "; 'inc/more.md' is looked for in the folder of 'docs/inc/part.md', \
                     which names it — if this is a Bazel build";
        assert!(message.contains(start), "{message}");
    }

    #[test]
    fn test_start_in_an_included_file_is_said_only_where_it_matters() {
        // When / Then
        assert_ne!(start_in_an_included_file("a.md", Some("inc/b.md")), "");
        assert_eq!(start_in_an_included_file("/a.md", Some("inc/b.md")), "");
        assert_eq!(start_in_an_included_file("a.md", None), "");
    }

    #[test]
    fn test_load_gives_no_bazel_hint_for_a_file_that_is_there() {
        // Given — a declared file that is no UTF-8
        let dir = temp_document("not_utf8", &[]);
        std::fs::write(dir.join("latin1.csv"), b"Caf\xe9\n").expect("write temp file");
        let doc_path = dir.join("index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When
        let message = loader.load("latin1.csv", None).err().expect("an error");

        // Then
        assert!(message.contains("latin1.csv"), "{message}");
        assert!(!message.contains("parse_data"), "{message}");
    }

    #[test]
    fn test_load_names_a_generated_file_by_its_project_path() {
        // Given a generated fragment naming a generated neighbour, both below
        // the output directory only
        let dir = temp_document(
            "generated",
            &[("out/part.rst", "Part.\n"), ("out/rows.csv", "a\n")],
        );
        let args: Vec<String> = ["part.rst", "rows.csv"]
            .iter()
            .flat_map(|name| {
                [
                    "--parse-file".to_string(),
                    format!("gen/{name}"),
                    dir.join("out").join(name).to_string_lossy().into_owned(),
                ]
            })
            .collect();
        let relocated = RelocatedFiles::from_args(&args, "--parse-file").expect("should read");
        let loader = DocumentRelativeFiles::for_document("docs/index.rst", relocated);

        // When
        let part = loader.load("../gen/part.rst", None).expect("the fragment");
        let rows = loader
            .load("rows.csv", Some(&part.id))
            .expect("its neighbour");

        // Then
        assert_eq!(
            (part.id.as_str(), part.text.as_str()),
            ("gen/part.rst", "Part.\n")
        );
        assert_eq!(
            (rows.id.as_str(), rows.text.as_str()),
            ("gen/rows.csv", "a\n")
        );
    }

    #[test]
    fn test_failures_is_empty_before_any_read() {
        // Given / When
        let loader =
            DocumentRelativeFiles::for_document("docs/index.rst", RelocatedFiles::default());

        // Then
        assert!(loader.failures().is_empty());
    }

    #[test]
    fn test_failures_records_every_unreadable_path() {
        // Given
        let loader =
            DocumentRelativeFiles::for_document("docs/index.rst", RelocatedFiles::default());

        // When
        let _ = loader.load("first.csv", None);
        let _ = loader.load("second.csv", None);

        // Then
        let failures = loader.failures();
        assert_eq!(failures.len(), 2);
        assert!(failures[0].contains("docs/first.csv"), "{}", failures[0]);
        assert!(failures[1].contains("docs/second.csv"), "{}", failures[1]);
    }

    #[test]
    fn test_failures_stays_empty_after_a_successful_read() {
        // Given
        let dir = temp_document("success", &[("fruits.csv", "Apple, Red\n")]);
        let doc_path = dir.join("index.rst");
        let loader = DocumentRelativeFiles::for_document(
            doc_path.to_str().expect("utf-8 path"),
            RelocatedFiles::default(),
        );

        // When
        let _ = loader.load("fruits.csv", None);

        // Then
        assert!(loader.failures().is_empty());
    }

    #[test]
    fn test_parse_ctx_carries_both_the_domain_and_the_loader() {
        // Given
        let loader =
            DocumentRelativeFiles::for_document("docs/index.rst", RelocatedFiles::default());

        // When
        let ctx = parse_ctx(Domain::C, &loader);

        // Then
        assert_eq!(ctx.default_domain, Domain::C);
        assert!(ctx.load_file("nowhere.csv", None).is_err());
    }
}
