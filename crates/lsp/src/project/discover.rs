//! Finding a workspace folder's projects, and each project's documents.
//!
//! A directory holding a `conf.py` is the source root of a Sphinx project,
//! and a file belongs to the nearest project above it (ADR-038 §2); what lies
//! under no `conf.py` belongs to the folder itself, a project with no
//! configuration. One walk finds both, top-down, so a directory a project
//! excludes is never entered — not even to look for a `conf.py` in it — as
//! Sphinx never enters it.
//!
//! Two rules hold for every project, whatever it configures:
//!
//! - **A symlinked directory is not followed.** A Bazel workspace holds
//!   `bazel-bin`, `bazel-out` and friends — symlinks into the build's output,
//!   which mirror the whole source tree — so following them would index every
//!   document twice. Following links also risks a cycle. A symlinked *file* is
//!   a document like any other.
//! - **A hidden directory is skipped**: `.git`, `.venv`, `.tox` and the like
//!   hold tooling, never documentation.
//!
//! `.gitignore` is deliberately not consulted: which files a project
//! documents is a decision of its own configuration — `exclude_patterns` —
//! and generated sources, exactly what an ignore file lists, are often part
//! of it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rinx_ast::{Diagnostic, DiagnosticCode, Position, Span};
use rinx_parser::{ParserConfig, load_parser_config};

use super::conf_eval::{ConfEvaluation, ConfEvaluations};
use super::conf_source::{ConfSource, read_conf_source};
use super::model::{ProjectModel, ProjectSource, SourceLimit};
use super::needs::resolve_needs;
use super::sphinx_conf::read_conf;
use super::unread_markdown::{Found, unread_markdown};

/// The file that makes a directory a Sphinx project's source root.
pub(crate) const CONF_FILE: &str = "conf.py";
/// The file beside `conf.py` holding what a Bazel library's `parse_config`
/// names: the project's parse configuration.
pub(crate) const PARSER_CONFIG_FILE: &str = "rinx_parser.toml";
/// The file that makes a directory the root of a Bazel workspace.
pub(crate) const MODULE_FILE: &str = "MODULE.bazel";

/// The `MODULE.bazel` of the Bazel workspace holding `directory`: the
/// nearest at or above it.
#[must_use]
pub(crate) fn enclosing_module(directory: &Path) -> Option<PathBuf> {
    directory
        .ancestors()
        .map(|ancestor| ancestor.join(MODULE_FILE))
        .find(|module| module.is_file())
}

/// The limit of a project in `directory`, which no build describes yet: the
/// Bazel workspace that holds it, or else the nearest `conf.py`, beside which a
/// migration puts the workspace. The opened folder alone says nothing, since it
/// may be part of a project.
fn source_limit(directory: &Path) -> SourceLimit {
    let conf = || {
        let mut ancestors = directory.ancestors();
        ancestors.find(|ancestor| ancestor.join(CONF_FILE).is_file())
    };
    let module = enclosing_module(directory);
    let root = module.as_deref().and_then(Path::parent).or_else(conf);
    root.map_or(SourceLimit::Unknown, |root| {
        SourceLimit::Directory(root.to_path_buf())
    })
}

/// One project of a workspace folder, as found on the disk: its model, what
/// reading its `conf.py` found, and its documents, before any is parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredProject {
    pub model: ProjectModel,
    /// What reading `conf.py` found, positioned in it; empty for a folder.
    pub findings: Vec<Diagnostic>,
    /// The text of `conf.py`, which the findings' positions count in.
    pub conf_text: String,
    /// Every document, by its name, with its file — in the order Sphinx
    /// finds them.
    pub sources: Vec<(String, PathBuf)>,
    /// Whether reading `conf.py` without running it fell short, so running
    /// it — where that is allowed — would make the project's settings exact.
    pub wants_conf_run: bool,
}

impl DiscoveredProject {
    /// The project of a folder with no configuration at `root`, before its
    /// documents are found.
    #[must_use]
    pub fn folder(root: PathBuf) -> Self {
        let limit = source_limit(&root);
        let mut model = ProjectModel::folder(root);
        model.settings.parse.limit = limit;
        Self {
            model,
            findings: Vec::new(),
            conf_text: String::new(),
            sources: Vec::new(),
            wants_conf_run: false,
        }
    }
}

/// Every project under the workspace folder at `folder`, the folder's own
/// first — a Sphinx project when `conf.py` is at its root, else one with no
/// configuration — and nested ones in the order the walk meets them; each
/// `conf.py` read without running it.
#[must_use]
pub fn discover_projects(folder: &Path) -> Vec<DiscoveredProject> {
    discover_projects_with(folder, &ConfEvaluations::new(), Vec::new())
}

/// [`discover_projects`], taking what `evaluations` found running a
/// `conf.py` over reading it, for each whose text is still the text it ran,
/// and with the Bazel projects `bazel` — read from their manifests by
/// [`super::read_bazel_projects`] — after the others.
///
/// A file a Bazel project lists is its own, so the walk leaves it to that
/// project rather than to the folder or a `conf.py` above it.
#[must_use]
pub fn discover_projects_with(
    folder: &Path,
    evaluations: &ConfEvaluations,
    bazel: Vec<DiscoveredProject>,
) -> Vec<DiscoveredProject> {
    let claimed: BTreeSet<PathBuf> = bazel
        .iter()
        .flat_map(|project| project.sources.iter().map(|(_, path)| path.clone()))
        .collect();
    let mut projects = vec![
        sphinx_project_at(folder, evaluations)
            .unwrap_or_else(|| DiscoveredProject::folder(folder.to_path_buf())),
    ];
    let mut walk = Walk {
        evaluations,
        claimed: &claimed,
        unread_markdown: BTreeMap::new(),
    };
    walk.directory(folder, 0, &mut projects);
    for (index, unread) in walk.unread_markdown {
        let project = &mut projects[index];
        let run = evaluations.get(&project.model.source_root.join(CONF_FILE));
        let is_run =
            run.is_some_and(|run| run.outcome.is_ok() && run.conf_text == project.conf_text);
        let found = Found {
            unread,
            has_documents: !project.sources.is_empty(),
            is_run,
        };
        project
            .findings
            .extend(unread_markdown(&project.conf_text, found));
    }
    projects.extend(bazel);
    projects
}

/// The documents of the project `model` under `directory`, which holds no
/// `conf.py` of its own (see [`contains_conf`]).
#[must_use]
pub fn sources_under(model: &ProjectModel, directory: &Path) -> Vec<(String, PathBuf)> {
    let mut projects = vec![DiscoveredProject {
        model: model.clone(),
        findings: Vec::new(),
        conf_text: String::new(),
        sources: Vec::new(),
        wants_conf_run: false,
    }];
    let mut walk = Walk {
        evaluations: &ConfEvaluations::new(),
        claimed: &BTreeSet::new(),
        unread_markdown: BTreeMap::new(),
    };
    walk.directory(directory, 0, &mut projects);
    projects.swap_remove(0).sources
}

/// Whether a `conf.py` is at `path` or anywhere the walk would find one
/// under it.
#[must_use]
pub fn contains_conf(path: &Path) -> bool {
    if is_conf(path) {
        return true;
    }
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !is_hidden(&path) => pending.push(path),
                Ok(_) if is_conf(&path) => return true,
                _ => {}
            }
        }
    }
    false
}

/// Whether `path` names a `conf.py`.
#[must_use]
pub fn is_conf(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == CONF_FILE)
}

/// Whether `path` lies under `root` with no hidden component in between,
/// itself included.
#[must_use]
pub fn is_visible_under(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        !relative
            .components()
            .any(|component| component.as_os_str().to_string_lossy().starts_with('.'))
    })
}

/// The Sphinx project whose `conf.py` is in `directory`, if there is one. A
/// `conf.py` that cannot be read configures nothing, as an empty one would,
/// which is reported unless running it succeeded.
/// What running it found, in `evaluations`, is taken over reading it as long
/// as the file is unchanged since; a run that failed is reported, and the
/// file read.
fn sphinx_project_at(directory: &Path, evaluations: &ConfEvaluations) -> Option<DiscoveredProject> {
    let conf = directory.join(CONF_FILE);
    if !conf.is_file() {
        return None;
    }
    let ConfSource { text, fault } = read_conf_source(&conf);
    let evaluation = evaluations
        .get(&conf)
        .filter(|evaluation| evaluation.conf_text == text);
    let run = evaluation.and_then(|evaluation| evaluation.outcome.as_ref().ok());
    let (parser_config, parser_finding) = match read_parser_config(directory) {
        Ok(config) => (config, None),
        Err(finding) => (None, Some(finding)),
    };
    let readable = if fault.is_some() { "" } else { &text };
    let mut reading = read_conf(readable, run, parser_config);
    // Python may well read what rinx cannot, so a run is asked for, and one
    // that succeeds leaves nothing to report.
    let unreadable = fault.is_some();
    if run.is_none() {
        reading.findings.extend(fault);
    }
    if let Some(evaluation) = evaluation {
        reading.findings.extend(run_failure(evaluation));
    }
    if let Some(declaration) = &reading.needs {
        let needs = resolve_needs(directory, declaration, &mut reading.findings);
        reading
            .findings
            .sort_by_key(|finding| finding.span.map(|span| span.start));
        reading.settings.parse.schema = Arc::new(needs.schema);
        reading.settings.parse.import_keys = needs.import_keys;
        reading.settings.config_files = needs.files;
        if let Some(facts) = &mut reading.settings.conf_facts {
            facts.needs = Some(needs.converted);
        }
    }
    reading.settings.parse.limit = source_limit(directory);
    // Watched whether or not it exists, so creating one finds the project again.
    let parser_config = directory.join(PARSER_CONFIG_FILE);
    reading.settings.config_files.push(parser_config);
    reading.findings.extend(parser_finding);
    if let Some(values) = run {
        // A module `conf.py` imports changes what it computes, so editing
        // one finds the project again, as editing `conf.py` does.
        reading
            .settings
            .config_files
            .extend(values.imported.iter().cloned());
    }
    Some(DiscoveredProject {
        model: ProjectModel {
            source_root: directory.to_path_buf(),
            source: ProjectSource::SphinxConf { conf },
            settings: reading.settings,
        },
        findings: reading.findings,
        conf_text: text,
        sources: Vec::new(),
        wants_conf_run: reading.falls_short || unreadable,
    })
}

/// The `rinx_parser.toml` beside a `conf.py` in `directory`, if there is one:
/// what a Bazel library names as its `parse_config`. It replaces what `conf.py`
/// sets itself, as the build reads the file alone. A fault in it is reported on
/// `conf.py`.
fn read_parser_config(directory: &Path) -> Result<Option<ParserConfig>, Diagnostic> {
    let text = match fs::read_to_string(directory.join(PARSER_CONFIG_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(parser_config_finding(format!(
                "cannot read `{PARSER_CONFIG_FILE}`: {error}"
            )));
        }
    };
    load_parser_config(&text).map(Some).map_err(|errors| {
        parser_config_finding(format!(
            "`{PARSER_CONFIG_FILE}` is invalid, so rinx reads the project without it: {}",
            errors.join("; ")
        ))
    })
}

/// A finding about the `rinx_parser.toml` beside `conf.py`, which names no
/// line of `conf.py`.
fn parser_config_finding(message: String) -> Diagnostic {
    Diagnostic::without_span(DiagnosticCode::ConfParserConfigInvalid, message)
}

/// The finding that `evaluation`, a run of `conf.py`, failed — on the line
/// it failed at, or the first — if it did.
fn run_failure(evaluation: &ConfEvaluation) -> Option<Diagnostic> {
    let failure = evaluation.outcome.as_ref().err()?;
    let line = failure
        .line
        .and_then(|line| u32::try_from(line).ok())
        .unwrap_or(1);
    Some(Diagnostic::new(
        DiagnosticCode::ConfExecutionFailed,
        format!(
            "running `conf.py` with `{}` failed, so rinx reads it without running it: {}",
            evaluation.interpreter.display(),
            failure.message
        ),
        Span::new(Position::new(line, 1), Position::new(line, 1)),
    ))
}

/// What the walk is given: the runs of `conf.py` to take over reading them,
/// and the files a Bazel project lists, which no walked project takes.
struct Walk<'a> {
    evaluations: &'a ConfEvaluations,
    claimed: &'a BTreeSet<PathBuf>,
    /// How many Markdown files each Sphinx project has and does not read, by its
    /// place among the projects.
    unread_markdown: BTreeMap<usize, usize>,
}

impl Walk<'_> {
    /// Adds the documents in `directory`, and under it, to
    /// `projects[current]` — or to the project a deeper `conf.py` starts,
    /// added to `projects`.
    fn directory(
        &mut self,
        directory: &Path,
        current: usize,
        projects: &mut Vec<DiscoveredProject>,
    ) {
        let Ok(entries) = fs::read_dir(directory) else {
            // An unreadable corner of a workspace costs its own documents,
            // not everyone else's.
            return;
        };
        let mut files = Vec::new();
        let mut directories = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            // `DirEntry::file_type` does not follow symlinks, which is the
            // whole point: a symlinked directory reports as a symlink.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !is_hidden(&path) {
                    directories.push(path);
                }
            } else if (kind.is_file() || path.is_file()) && !self.claimed.contains(&path) {
                files.push(path);
            }
        }
        // Sphinx walks each directory's files in name order, and the first
        // file of a document is the one it reads.
        files.sort();
        directories.sort();
        let mut seen: BTreeMap<String, PathBuf> = BTreeMap::new();
        for file in files {
            let project = &mut projects[current];
            let Some(doc_path) = project.model.doc_path_of(&file) else {
                if project.model.leaves_markdown_unread(&file) {
                    *self.unread_markdown.entry(current).or_default() += 1;
                }
                continue;
            };
            if let Some(first) = seen.get(&doc_path) {
                project.findings.push(duplicate_source(first, &file));
                continue;
            }
            seen.insert(doc_path.clone(), file.clone());
            project.sources.push((doc_path, file));
        }
        for subdirectory in directories {
            if !projects[current].model.enters(&subdirectory) {
                continue;
            }
            match sphinx_project_at(&subdirectory, self.evaluations) {
                Some(nested) => {
                    projects.push(nested);
                    let index = projects.len() - 1;
                    self.directory(&subdirectory, index, projects);
                }
                None => self.directory(&subdirectory, current, projects),
            }
        }
    }
}

/// The finding that `second` is the same document as `first`, which wins.
fn duplicate_source(first: &Path, second: &Path) -> Diagnostic {
    let name = |path: &Path| {
        path.file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    Diagnostic::without_span(
        DiagnosticCode::ConfDuplicateSource,
        format!(
            "`{}` and `{}` are one document under two source suffixes; `{}` is used",
            name(first),
            name(second),
            name(first)
        ),
    )
}

/// Whether the last component of `path` starts with a dot.
fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::super::conf_eval::{ConfFailure, ConfValues};
    use super::*;

    /// A fresh directory under the system's temporary one, holding `files`
    /// (relative paths, each written with `text`).
    fn temp_tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("rinx_lsp_discover_{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        for (file, text) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file has a parent")).expect("mkdir");
            fs::write(&path, text).expect("write");
        }
        root
    }

    #[test]
    fn test_enclosing_module_finds_the_nearest_module_above() {
        // Given
        let root = temp_tree("module", &[("MODULE.bazel", ""), ("Doc/conf.py", "")]);

        // When / Then
        assert_eq!(
            enclosing_module(&root.join("Doc")),
            Some(root.join("MODULE.bazel"))
        );
    }

    #[test]
    fn test_the_limit_of_a_project_is_its_workspace_or_else_the_nearest_conf_py() {
        for (name, files, opened, expected) in [
            // The workspace, above and below a `conf.py`
            (
                "workspace",
                &["MODULE.bazel", "docs/conf.py"][..],
                "",
                &[Some(""), Some("")][..],
            ),
            (
                "conf_below",
                &["MODULE.bazel", "d/conf.py", "d/a/x"],
                "d/a",
                &[Some("")],
            ),
            (
                "conf_above",
                &["conf.py", "w/MODULE.bazel", "w/a/x"],
                "w/a",
                &[Some("w")],
            ),
            // A folder with a `conf.py` of its own, and one in such a project
            ("own_conf", &["conf.py", "d/conf.py"], "d", &[Some("d")]),
            (
                "part",
                &["conf.py", "d/conf.py", "d/a/b/x"],
                "d/a/b",
                &[Some("d")],
            ),
            // A folder above several projects, and one of none
            (
                "above",
                &["a/conf.py", "b/conf.py", "x"],
                "",
                &[None, Some("a"), Some("b")],
            ),
            ("no_project", &["a/b/x"], "a/b", &[None]),
        ] {
            // Given
            let files: Vec<_> = files.iter().map(|file| (*file, "")).collect();
            let root = temp_tree(&format!("limit_{name}"), &files);

            // When
            let projects = discover_projects(&root.join(opened));

            // Then
            let limits: Vec<_> = projects
                .into_iter()
                .map(|project| project.model.settings.parse.limit)
                .collect();
            let expected: Vec<_> = expected
                .iter()
                .map(|directory| match directory {
                    Some("") => SourceLimit::Directory(root.clone()),
                    Some(directory) => SourceLimit::Directory(root.join(directory)),
                    None => SourceLimit::Unknown,
                })
                .collect();
            assert_eq!(limits, expected, "{name}");
        }
    }

    fn names(project: &DiscoveredProject) -> Vec<&str> {
        project
            .sources
            .iter()
            .map(|(doc_path, _)| doc_path.as_str())
            .collect()
    }

    fn roots(root: &Path, projects: &[DiscoveredProject]) -> Vec<String> {
        projects
            .iter()
            .map(|project| {
                project
                    .model
                    .source_root
                    .strip_prefix(root)
                    .expect("under the folder")
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn test_discover_projects_finds_every_rst_file_of_a_plain_folder() {
        // Given
        let root = temp_tree(
            "nested",
            &[
                ("index.rst", "x"),
                ("guide/setup.rst", "x"),
                ("guide/notes.txt", "x"),
                ("a/b/c.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].model.source, ProjectSource::Folder);
        assert_eq!(
            names(&projects[0]),
            ["index.rst", "a/b/c.rst", "guide/setup.rst"]
        );
    }

    #[test]
    fn test_discover_projects_skips_hidden_directories() {
        // Given
        let root = temp_tree(
            "hidden",
            &[
                ("index.rst", "x"),
                (".venv/lib/readme.rst", "x"),
                (".git/x.rst", "x"),
            ],
        );

        // When / Then
        assert_eq!(names(&discover_projects(&root)[0]), ["index.rst"]);
    }

    #[cfg(unix)]
    #[test]
    fn test_discover_projects_does_not_follow_a_symlinked_directory() {
        // Given — a Bazel-style convenience link mirroring the tree.
        let root = temp_tree("symlink", &[("index.rst", "x")]);
        std::os::unix::fs::symlink(&root, root.join("bazel-out")).expect("symlink");

        // When / Then — the document once, not again through the link.
        assert_eq!(names(&discover_projects(&root)[0]), ["index.rst"]);
    }

    #[cfg(unix)]
    #[test]
    fn test_discover_projects_keeps_a_symlinked_file() {
        // Given — a generated document linked into the tree.
        let root = temp_tree("linked_file", &[("generated/api.rst", "x")]);
        std::os::unix::fs::symlink(root.join("generated/api.rst"), root.join("api.rst"))
            .expect("symlink");

        // When / Then
        assert_eq!(
            names(&discover_projects(&root)[0]),
            ["api.rst", "generated/api.rst"]
        );
    }

    #[test]
    fn test_discover_projects_reads_a_conf_py_at_the_folders_root() {
        // Given
        let root = temp_tree(
            "conf_at_root",
            &[
                (
                    "conf.py",
                    "root_doc = 'contents'\nexclude_patterns = ['drafts']\n",
                ),
                ("contents.rst", "x"),
                ("drafts/wip.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].model.source,
            ProjectSource::SphinxConf {
                conf: root.join("conf.py")
            }
        );
        assert_eq!(projects[0].model.settings.root_doc, "contents");
        assert_eq!(names(&projects[0]), ["contents.rst"]);
        assert!(projects[0].conf_text.contains("contents"));
    }

    #[test]
    fn test_discover_projects_reads_a_conf_py_in_the_encoding_it_declares() {
        // Given — Latin-1 declared by a cookie, and UTF-8 behind a byte
        // order mark
        for (name, conf) in [
            (
                "conf_latin_1",
                &b"# -*- coding: latin-1 -*-\nauthor = 'Ren\xe9'\nroot_doc = 'contents'\n"[..],
            ),
            ("conf_bom", b"\xef\xbb\xbfroot_doc = 'contents'\n"),
        ] {
            let root = temp_tree(name, &[("contents.rst", "x")]);
            fs::write(root.join("conf.py"), conf).expect("conf.py");

            // When
            let projects = discover_projects(&root);

            // Then
            assert_eq!(projects[0].model.settings.root_doc, "contents");
            assert_eq!(projects[0].findings, []);
        }
    }

    #[test]
    fn test_discover_projects_reports_a_conf_py_it_cannot_decode() {
        // Given
        for (name, conf, line) in [
            (
                "conf_unknown_encoding",
                &b"# coding: shift_jis\nroot_doc = 'contents'\n"[..],
                1,
            ),
            (
                "conf_bad_bytes",
                b"root_doc = 'contents'\nauthor = '\xe9'\n",
                2,
            ),
        ] {
            let root = temp_tree(name, &[("contents.rst", "x")]);
            fs::write(root.join("conf.py"), conf).expect("conf.py");

            // When
            let projects = discover_projects(&root);

            // Then — the defaults, said on the line at fault, and a run asked for
            let project = &projects[0];
            assert_eq!(project.model.settings.root_doc, "index");
            let found: Vec<_> = project
                .findings
                .iter()
                .map(|finding| (finding.code, finding.span.map(|span| span.start.line)))
                .collect();
            assert_eq!(found, [(DiagnosticCode::ConfFileUnreadable, Some(line))]);
            assert!(project.wants_conf_run);
        }
    }

    #[test]
    fn test_discover_projects_gives_a_file_to_the_nearest_project() {
        // Given
        let root = temp_tree(
            "nearest",
            &[
                ("README.rst", "x"),
                ("docs/conf.py", ""),
                ("docs/index.rst", "x"),
                ("docs/api/conf.py", ""),
                ("docs/api/index.rst", "x"),
                ("tools/notes.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(roots(&root, &projects), ["", "docs", "docs/api"]);
        assert_eq!(names(&projects[0]), ["README.rst", "tools/notes.rst"]);
        assert_eq!(names(&projects[1]), ["index.rst"]);
        assert_eq!(names(&projects[2]), ["index.rst"]);
    }

    #[test]
    fn test_discover_projects_does_not_look_inside_an_excluded_directory() {
        // Given — a virtual environment inside the project, as CPython's
        // `venv/*` excludes
        let root = temp_tree(
            "excluded_conf",
            &[
                ("conf.py", "exclude_patterns = ['venv/*']\n"),
                ("index.rst", "x"),
                ("venv/lib/pkg/conf.py", ""),
                ("venv/lib/pkg/readme.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(projects.len(), 1);
        assert_eq!(names(&projects[0]), ["index.rst"]);
    }

    #[test]
    fn test_discover_projects_does_not_enter_a_decomposed_directory_a_composed_pattern_excludes() {
        // Given — a directory saved as `café` in NFD, as macOS often does, and
        // the pattern written in NFC
        let root = temp_tree(
            "excluded_nfd",
            &[
                ("conf.py", "exclude_patterns = ['caf\u{e9}']\n"),
                ("index.rst", "x"),
                ("cafe\u{301}/menu.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(names(&projects[0]), ["index.rst"]);
    }

    #[test]
    fn test_discover_projects_reports_one_document_under_two_suffixes() {
        // Given
        let root = temp_tree(
            "duplicate",
            &[
                ("conf.py", "source_suffix = ['.txt', '.rst']\n"),
                ("intro.rst", "x"),
                ("intro.txt", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then — the first file by name, as Sphinx's walk meets it
        assert_eq!(
            projects[0].sources,
            [("intro.rst".to_string(), root.join("intro.rst"))]
        );
        assert_eq!(projects[0].findings.len(), 1);
        assert_eq!(
            projects[0].findings[0].code,
            DiagnosticCode::ConfDuplicateSource
        );
        assert!(
            projects[0].findings[0]
                .message
                .contains("`intro.rst` is used")
        );
    }

    #[test]
    fn test_discover_projects_has_the_markdown_of_a_project_with_myst_parser() {
        // Given — a package with a README, a changelog and tools of its own,
        // whose documentation is in `docs`
        let root = temp_tree(
            "markdown",
            &[
                ("README.md", "x"),
                ("notes.rst", "x"),
                ("node_modules/a/README.md", "x"),
                ("rst/conf.py", "extensions = ['sphinx.ext.math']\n"),
                ("rst/index.rst", "x"),
                ("rst/README.md", "x"),
                (
                    "docs/conf.py",
                    "extensions = ['myst_parser']\nexclude_patterns = ['drafts']\n",
                ),
                ("docs/index.md", "x"),
                ("docs/a.rst", "x"),
                ("docs/a.md", "x"),
                ("docs/drafts/b.md", "x"),
                ("docs/.venv/c.md", "x"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        let found: Vec<_> = projects.iter().map(names).collect();
        assert_eq!(
            found,
            [
                vec!["notes.rst"],
                vec!["a.md", "a.rst", "index.md"],
                vec!["index.rst"],
            ]
        );
        assert!(projects.iter().all(|project| project.findings.is_empty()));
    }

    #[test]
    fn test_discover_projects_finds_nothing_in_a_missing_folder() {
        // Given
        let root = std::env::temp_dir().join("rinx_lsp_discover_missing_folder_does_not_exist");

        // When
        let projects = discover_projects(&root);

        // Then
        assert_eq!(projects.len(), 1);
        assert!(projects[0].sources.is_empty());
    }

    #[test]
    fn test_sources_under_finds_a_projects_documents_in_one_directory() {
        // Given
        let root = temp_tree(
            "sources_under",
            &[
                ("conf.py", "exclude_patterns = ['new/skip.rst']\n"),
                ("new/a.rst", "x"),
                ("new/skip.rst", "x"),
                ("old.rst", "x"),
            ],
        );
        let model = discover_projects(&root).swap_remove(0).model;

        // When
        let sources = sources_under(&model, &root.join("new"));

        // Then
        assert_eq!(sources, [("new/a.rst".to_string(), root.join("new/a.rst"))]);
    }

    #[test]
    fn test_contains_conf_finds_a_conf_py_at_or_under_a_path() {
        // Given
        let root = temp_tree(
            "contains_conf",
            &[
                ("a/b/conf.py", ""),
                ("c/x.rst", "x"),
                (".hidden/conf.py", ""),
            ],
        );

        // When / Then
        assert!(contains_conf(&root.join("a")));
        assert!(contains_conf(&root.join("a/b/conf.py")));
        assert!(!contains_conf(&root.join("c")));
        assert!(!contains_conf(&root.join(".hidden").join("x")));
    }

    #[test]
    fn test_is_visible_under_refuses_a_hidden_path_and_one_outside() {
        // Given
        let root = Path::new("/work/.config/docs");

        // When / Then — the root's own hidden ancestors do not count
        assert!(is_visible_under(
            root,
            Path::new("/work/.config/docs/guide")
        ));
        assert!(!is_visible_under(
            root,
            Path::new("/work/.config/docs/.git")
        ));
        assert!(!is_visible_under(root, Path::new("/work/other")));
    }

    /// A run of `conf.py` holding `text`, coming to `outcome`.
    fn evaluation(text: &str, outcome: super::super::conf_eval::ConfOutcome) -> ConfEvaluation {
        ConfEvaluation {
            conf_text: text.to_string(),
            interpreter: PathBuf::from("/venv/bin/python"),
            outcome,
        }
    }

    const COMPUTED: &str = "exclude_patterns = [name for name in ['drafts']]\n";

    #[test]
    fn test_discover_projects_with_leaves_a_bazel_projects_files_to_it() {
        // Given a Bazel project listing `listed.rst` of the folder
        let root = temp_tree(
            "bazel_claimed",
            &[("listed.rst", "Listed\n"), ("other.rst", "Other\n")],
        );
        let bazel = DiscoveredProject {
            sources: vec![("listed.rst".to_string(), root.join("listed.rst"))],
            ..DiscoveredProject::folder(root.clone())
        };

        // When
        let projects = discover_projects_with(&root, &ConfEvaluations::new(), vec![bazel]);

        // Then the folder takes only the other file, and the Bazel project
        // comes after it
        assert_eq!(projects.len(), 2);
        assert_eq!(names(&projects[0]), ["other.rst"]);
        assert_eq!(names(&projects[1]), ["listed.rst"]);
    }

    #[test]
    fn test_discover_projects_with_takes_a_run_of_conf_py_as_it_is() {
        // Given a run excluding `drafts`, which imported `paths.py`
        let root = temp_tree(
            "conf_ran",
            &[
                ("conf.py", COMPUTED),
                ("index.rst", "x"),
                ("drafts/wip.rst", "x"),
            ],
        );
        let output = serde_json::json!({
            "values": {"exclude_patterns": "['drafts']"},
            "imported": [root.join("paths.py")],
        });
        let values = super::super::conf_eval::read_output_for_tests(&output.to_string());
        let evaluations =
            ConfEvaluations::from([(root.join("conf.py"), evaluation(COMPUTED, Ok(values)))]);

        // When
        let projects = discover_projects_with(&root, &evaluations, Vec::new());

        // Then
        assert_eq!(names(&projects[0]), ["index.rst"]);
        assert_eq!(projects[0].findings, []);
        assert!(projects[0].wants_conf_run);
        assert!(
            projects[0]
                .model
                .settings
                .config_files
                .contains(&root.join("paths.py"))
        );
    }

    #[test]
    fn test_discover_projects_takes_a_run_of_a_conf_py_it_cannot_decode() {
        // Given — Python read the encoding rinx does not know
        let conf = "# coding: iso-8859-15\nexclude_patterns = ['drafts']\n";
        let root = temp_tree(
            "conf_undecodable_ran",
            &[
                ("conf.py", conf),
                ("index.rst", "x"),
                ("drafts/wip.rst", "x"),
            ],
        );
        let output = serde_json::json!({
            "values": {"exclude_patterns": "['drafts']"},
            "imported": [],
        });
        let values = super::super::conf_eval::read_output_for_tests(&output.to_string());
        let evaluations =
            ConfEvaluations::from([(root.join("conf.py"), evaluation(conf, Ok(values)))]);

        // When
        let projects = discover_projects_with(&root, &evaluations, Vec::new());

        // Then
        assert_eq!(names(&projects[0]), ["index.rst"]);
        assert_eq!(projects[0].findings, []);
    }

    #[test]
    fn test_discover_projects_reads_the_parser_config_beside_conf_py() {
        // Given
        let root = temp_tree(
            "parser_config",
            &[
                ("conf.py", ""),
                ("rinx_parser.toml", "ignored_roles = [\"issue\"]\n"),
                ("index.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects_with(&root, &ConfEvaluations::new(), Vec::new());

        // Then
        let settings = &projects[0].model.settings;
        assert!(settings.parse.config.ignored_roles.contains("issue"));
        assert!(
            settings
                .config_files
                .contains(&root.join("rinx_parser.toml"))
        );
        assert_eq!(projects[0].findings, []);
    }

    #[test]
    fn test_discover_projects_lets_the_parser_config_decide_over_conf_py() {
        // Given — the build reads the file alone
        let root = temp_tree(
            "parser_config_smartquotes",
            &[
                ("conf.py", "smartquotes = False\n"),
                ("rinx_parser.toml", ""),
                ("index.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects_with(&root, &ConfEvaluations::new(), Vec::new());

        // Then
        assert!(projects[0].model.settings.parse.config.smartquotes);
    }

    #[test]
    fn test_discover_projects_watches_a_parser_config_not_written_yet() {
        // Given
        let root = temp_tree(
            "parser_config_absent",
            &[("conf.py", ""), ("index.rst", "x")],
        );

        // When
        let projects = discover_projects_with(&root, &ConfEvaluations::new(), Vec::new());

        // Then
        let settings = &projects[0].model.settings;
        assert_eq!(
            &settings.parse.config,
            rinx_parser::ParserConfig::empty_ref()
        );
        assert!(
            settings
                .config_files
                .contains(&root.join("rinx_parser.toml"))
        );
    }

    #[test]
    fn test_discover_projects_reports_an_invalid_parser_config_on_conf_py() {
        // Given
        let root = temp_tree(
            "parser_config_invalid",
            &[
                ("conf.py", ""),
                ("rinx_parser.toml", "ignored_roles = [\"ref\"]\n"),
                ("index.rst", "x"),
            ],
        );

        // When
        let projects = discover_projects_with(&root, &ConfEvaluations::new(), Vec::new());

        // Then
        let findings = &projects[0].findings;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].code, DiagnosticCode::ConfParserConfigInvalid);
        assert!(
            findings[0].message.contains("'ref' is one rinx implements"),
            "{}",
            findings[0].message
        );
        assert_eq!(
            &projects[0].model.settings.parse.config,
            rinx_parser::ParserConfig::empty_ref()
        );
    }

    #[test]
    fn test_discover_projects_with_reads_a_conf_py_edited_since_its_run() {
        // Given a run of an earlier text
        let root = temp_tree(
            "conf_edited",
            &[("conf.py", COMPUTED), ("drafts/wip.rst", "x")],
        );
        let evaluations = ConfEvaluations::from([(
            root.join("conf.py"),
            evaluation("exclude_patterns = []\n", Ok(ConfValues::default())),
        )]);

        // When
        let projects = discover_projects_with(&root, &evaluations, Vec::new());

        // Then it is read, as if it had never run
        assert_eq!(names(&projects[0]), ["drafts/wip.rst"]);
        assert_eq!(projects[0].findings.len(), 1);
        assert_eq!(
            projects[0].findings[0].code,
            DiagnosticCode::ConfUnreadSetting
        );
    }

    #[test]
    fn test_discover_projects_with_reports_a_failed_run_on_its_line() {
        // Given
        let root = temp_tree("conf_failed", &[("conf.py", COMPUTED)]);
        let failure = ConfFailure {
            message: "ImportError: no".to_string(),
            line: Some(1),
        };
        let evaluations =
            ConfEvaluations::from([(root.join("conf.py"), evaluation(COMPUTED, Err(failure)))]);

        // When
        let projects = discover_projects_with(&root, &evaluations, Vec::new());

        // Then the reading stands beside the failure
        let codes: Vec<(DiagnosticCode, Option<u32>)> = projects[0]
            .findings
            .iter()
            .map(|finding| (finding.code, finding.span.map(|span| span.start.line)))
            .collect();
        assert_eq!(
            codes,
            [
                (DiagnosticCode::ConfUnreadSetting, Some(1)),
                (DiagnosticCode::ConfExecutionFailed, Some(1)),
            ]
        );
        assert!(
            projects[0].findings[1].message.contains("/venv/bin/python")
                && projects[0].findings[1].message.contains("ImportError: no")
        );
    }

    #[test]
    fn test_run_failure_lands_on_the_first_line_without_one() {
        // Given
        let failed = evaluation(
            "",
            Err(ConfFailure {
                message: "timed out".to_string(),
                line: None,
            }),
        );

        // When
        let finding = run_failure(&failed).expect("a finding");

        // Then
        assert_eq!(finding.span.map(|span| span.start.line), Some(1));
        assert_eq!(
            run_failure(&evaluation("", Ok(ConfValues::default()))),
            None
        );
    }

    #[test]
    fn test_markdown_that_may_be_meant_to_be_read_is_reported_on_conf_py() {
        // Given
        let conf =
            "extensions = []\nextensions.append('myst_parser')\nexclude_patterns = ['x.md']\n";
        let root = temp_tree(
            "unread_markdown",
            &[
                ("conf.py", conf),
                ("index.rst", "x"),
                ("a.md", "x"),
                ("x.md", "x"),
                ("rst/conf.py", "extensions = []\n"),
                ("rst/index.rst", "x"),
                ("rst/README.md", "x"),
            ],
        );
        let evaluation = ConfEvaluation {
            conf_text: conf.to_string(),
            interpreter: PathBuf::from("python"),
            outcome: Ok(ConfValues::default()),
        };
        let run = ConfEvaluations::from([(root.join("conf.py"), evaluation)]);

        // When
        let read = discover_projects(&root);
        let run = discover_projects_with(&root, &run, Vec::new());

        // Then
        let about_markdown = |project: &DiscoveredProject| -> Vec<String> {
            let findings = project
                .findings
                .iter()
                .map(|finding| finding.message.clone());
            findings
                .filter(|message| message.contains("`.md`"))
                .collect()
        };
        let found = about_markdown(&read[0]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].starts_with("1 `.md` file is not read"),
            "{found:?}"
        );
        assert_eq!(read[1].findings, []);
        assert_eq!(about_markdown(&run[0]), Vec::<String>::new());
    }

    #[test]
    fn test_an_invalid_parser_config_leaves_the_decision_to_conf_py() {
        // Given
        let root = temp_tree(
            "invalid_parser_config",
            &[
                ("conf.py", "smartquotes = 3\n"),
                ("rinx_parser.toml", "nonsense = 1\n"),
            ],
        );

        // When
        let projects = discover_projects(&root);

        // Then
        let codes: Vec<_> = projects[0].findings.iter().map(|it| it.code).collect();
        assert_eq!(
            codes,
            [
                DiagnosticCode::ConfInvalidValue,
                DiagnosticCode::ConfParserConfigInvalid
            ]
        );
    }
}
