//! What migrating one Sphinx project writes, worked out from what the server
//! already knows of it.
//!
//! The project's documents were parsed by the server's own scan, so what
//! each read, showed, linked and drew is known exactly: the library declares
//! those files, and no globbing heuristic stands between a document and the
//! build that must find what it names.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rinx_ast::{Domain, SourceFormat, normalize_path};
use rinx_index::{SEARCH_PAGE, UnprefixedTypes, page_path};
use rinx_parser::ParserConfig;
use rinx_pyconf::{ModuleReading, read_module};
use toml::{Table, Value};

use super::build_file::{BuildFile, SiteSearch};
use super::finding::MigrationFinding;
use super::left_out::left_out_findings;
use super::module_bazel::{appended_dependency, depends_on_rinx, new_module};
use super::package::{PackageListing, exported_file, list_package, relative_to};
use super::rinx_toml::SiteSettings;
use super::srcs::{formats_of, srcs_excludes};
use crate::project::{
    ConfFacts, ConvertedNeeds, DEFAULT_DISABLED_REFTYPES, IndexedDocument, MODULE_FILE,
    PARSER_CONFIG_FILE, Project, ProjectModel, ProjectSettings, ProjectSource, SourceSuffix,
    UnreadFact, enclosing_module,
};

/// The build file a migration writes beside `conf.py`.
const BUILD_FILE: &str = "BUILD.bazel";
/// The site configuration it writes.
const SITE_CONFIG_FILE: &str = "rinx.toml";
/// The entity schema it writes for a sphinx-needs project.
const ENTITY_SCHEMA_FILE: &str = "entities.toml";
/// The files `rst_prolog` and `rst_epilog` are written into — not `.rst`, so
/// neither the library's glob nor Sphinx takes them for documents.
const PROLOG_FILE: &str = "rst_prolog.txt";
const EPILOG_FILE: &str = "rst_epilog.txt";
/// The convenience symlinks Bazel creates in its workspace's root.
const OUTPUT_SYMLINKS: &str = "bazel-*/**";

/// What a migration may be told beyond what the project says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationOptions {
    /// Render every document as a Jinja template first — what a
    /// `source-read` hook in `conf.py` does, which reading it cannot see.
    pub jinja: bool,
}

/// The files a migration writes, and what it could not carry over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationPlan {
    pub files: Vec<PlannedFile>,
    pub findings: Vec<MigrationFinding>,
}

/// One file a migration writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// Absolute.
    pub path: PathBuf,
    pub content: PlannedContent,
}

/// How a planned file is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedContent {
    /// A new file, with this text.
    Create(String),
    /// This text added to the end of the existing file.
    Append(String),
}

impl MigrationPlan {
    /// The files the plan would create that exist already — which a
    /// migration never overwrites.
    #[must_use]
    pub fn conflicts(&self) -> Vec<&Path> {
        self.files
            .iter()
            .filter(|file| matches!(file.content, PlannedContent::Create(_)) && file.path.exists())
            .map(|file| file.path.as_path())
            .collect()
    }
}

/// The `rinx_parser.toml` saying what `conf.py` itself sets of `config`, empty
/// when that is the default. `myst` is its `[myst]` table.
fn parser_config_text(config: &ParserConfig, myst: Table) -> String {
    let mut text: String = [
        ("smartquotes = false\n", config.smartquotes),
        (
            "add_function_parentheses = false\n",
            config.add_function_parentheses,
        ),
    ]
    .into_iter()
    .filter_map(|(line, is_on)| (!is_on).then_some(line))
    .collect();
    if !myst.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        let table = Table::from_iter([("myst".to_string(), Value::Table(myst))]);
        text.push_str(&toml::to_string(&table).unwrap_or_default());
    }
    text
}

/// The line on which `module`, a `conf.py`, binds `setting`, counted from one.
pub(super) fn line_of(module: &ModuleReading, setting: &str) -> Option<u32> {
    u32::try_from(module.binding(setting)?.target.start.line).ok()
}

/// What could not be read of the `conf.py` at `conf`, or is refused: `findings`,
/// which the editor shows there, then each of `unread`, which only a migration
/// asks for and `module` binds.
fn conf_findings(
    conf: &Path,
    findings: &[rinx_ast::Diagnostic],
    unread: &[UnreadFact],
    module: &ModuleReading,
) -> Vec<MigrationFinding> {
    let unread = unread.iter().map(|fact| MigrationFinding::UnreadSetting {
        setting: fact.setting.clone(),
        path: conf.to_path_buf(),
        line: match fact.item {
            Some(place) => u32::try_from(place.start.line).ok(),
            None => line_of(module, &fact.setting),
        },
        is_item: fact.item.is_some(),
    });
    findings
        .iter()
        .filter_map(|finding| MigrationFinding::of_conf(conf, finding))
        .chain(unread)
        .collect()
}

/// The one of `documents`, each relative to `package`, that is written where
/// the site's search page is, which the build refuses.
///
/// The build names a page by its document's path from the workspace's root, so
/// only a project standing there can.
fn document_on_the_search_page<'a>(
    documents: &'a BTreeSet<String>,
    package: &str,
) -> Option<&'a str> {
    documents
        .iter()
        .filter(|_| package.is_empty())
        .find(|document| page_path(document) == SEARCH_PAGE.path)
        .map(String::as_str)
}

/// What migrating `project` writes, or `None` when it is no Sphinx project.
pub fn plan_migration(project: &mut Project, options: &MigrationOptions) -> Option<MigrationPlan> {
    let ProjectSource::SphinxConf { conf } = &project.model().source else {
        return None;
    };
    let conf = conf.clone();
    let index = project.project_index();
    let py_modules = index
        .names_by_namespace()
        .any(|(_, names)| !names.modules.is_empty());
    // The files that plain Markdown links lead to: such a link says nothing of
    // whether it means a document or a file, which the index knows.
    let linked_files = index.linked_files.clone();
    let root = project.root().to_path_buf();
    let settings = &project.model().settings;
    let facts = settings.conf_facts.clone().unwrap_or_default();
    let module = enclosing_module(&root);
    let workspace = module
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(&root)
        .to_path_buf();
    let package = relative_to(&root, &workspace).unwrap_or_default();
    let listing = list_package(&root);
    let (shown_in_conf, conf_text) = project.conf_findings();
    let conf_module = read_module(conf_text);
    let mut findings = conf_findings(&conf, &shown_in_conf, &facts.unread, &conf_module);
    let extensions = settings.strictness.declared_extensions();
    findings.extend(left_out_findings(&conf, &facts, &extensions, &conf_module));
    let mut planner = Planner {
        root: &root,
        workspace: &workspace,
        listing: &listing,
        findings,
        docnames: BTreeMap::new(),
        renamed: BTreeMap::new(),
    };

    let mut documents = BTreeSet::new();
    let mut named = NamedFiles::default();
    for path in &linked_files {
        named.add(Path::new(path), project.model(), |named| {
            &mut named.downloads
        });
    }
    for indexed in project.indexed() {
        if let Some(source) = project.model().source_suffix_of(&indexed.path) {
            match planner.document(&indexed.path, source) {
                Placement::Library(document) => {
                    documents.insert(document);
                }
                Placement::Left => {}
                Placement::Double => continue,
            }
        }
        named.add_all_of(indexed, project.model());
    }
    planner.report_renamed();

    let search = match document_on_the_search_page(&documents, &package) {
        Some(document) => {
            planner.findings.push(MigrationFinding::SearchPageTaken {
                path: root.join(document),
            });
            SiteSearch::PageTaken
        }
        None => SiteSearch::On,
    };
    if documents.is_empty() {
        // Where `conf.py` has `extensions`, its findings say why.
        let is_markdown =
            |file: &String| SourceFormat::of_path(file) == Some(SourceFormat::Markdown);
        let leaves_markdown = !reads_markdown(settings)
            && conf_module.binding("extensions").is_none()
            && listing.source_files.iter().any(is_markdown);
        planner.findings.push(MigrationFinding::NoDocuments {
            path: root.clone(),
            leaves_markdown,
        });
    }
    planner
        .findings
        .extend(enabled_types(&conf, settings, &conf_module));
    let formats = formats_of(&documents);
    let candidates = listing
        .source_files
        .iter()
        .filter(|file| SourceFormat::of_path(file).is_some_and(|format| formats.contains(&format)))
        .cloned()
        .collect();
    let mut srcs_excludes = srcs_excludes(&candidates, &documents);
    srcs_excludes.extend(
        listing
            .linked_directories
            .iter()
            .map(|directory| format!("{directory}/**")),
    );
    if package.is_empty() {
        srcs_excludes.push(OUTPUT_SYMLINKS.to_string());
    }
    srcs_excludes.sort();
    srcs_excludes.dedup();

    let mut files = Vec::new();
    let mut create = |name: &str, text: String| {
        files.push(PlannedFile {
            path: root.join(name),
            content: PlannedContent::Create(text),
        });
        Some(name.to_string())
    };
    let is_document = |path: &Path| project.model().source_suffix_of(path).is_some();
    let rst_prolog = settings.parse.prolog.as_ref().and_then(|splice| {
        let name = splice_file(PROLOG_FILE, is_document);
        create(name, with_final_newline(&splice.text))
    });
    let rst_epilog = settings.parse.epilog.as_ref().and_then(|splice| {
        let name = splice_file(EPILOG_FILE, is_document);
        create(name, with_final_newline(&splice.text))
    });
    let parse_config = if root.join(PARSER_CONFIG_FILE).is_file() {
        Some(PARSER_CONFIG_FILE.to_string())
    } else {
        let myst = settings.parse.config.myst.to_table();
        let line = line_of(&conf_module, "myst_substitutions");
        let path = || conf.clone();
        let left_out = myst.left_out.into_iter().map(|name| {
            let path = path();
            MigrationFinding::Substitution { name, path, line }
        });
        planner.findings.extend(left_out);
        let unread = myst.unread.into_iter().map(|name| {
            let path = path();
            MigrationFinding::UnreadSubstitution { name, path, line }
        });
        planner.findings.extend(unread);
        let text = parser_config_text(&settings.parse.config, myst.table);
        (!text.is_empty())
            .then(|| create(PARSER_CONFIG_FILE, text))
            .flatten()
    };
    let entity_schema = match &facts.needs {
        Some(ConvertedNeeds::Schema { toml, unconverted }) => {
            planner.findings.extend(unconverted.iter().map(|entry| {
                MigrationFinding::NeedsUnconverted {
                    entry: entry.clone(),
                }
            }));
            create(ENTITY_SCHEMA_FILE, toml.clone())
        }
        Some(ConvertedNeeds::Invalid) => {
            planner.findings.push(MigrationFinding::NeedsInvalid);
            None
        }
        None => None,
    };
    planner
        .findings
        .extend(
            settings
                .intersphinx
                .entries
                .iter()
                .map(|entry| MigrationFinding::Inventory {
                    name: entry.name.as_str().to_string(),
                    base_url: entry.base_url.clone(),
                }),
        );

    planner.report_refused(&named.refused);
    let build = BuildFile {
        formats,
        srcs_excludes,
        parse_data: planner.declared(&named.reads),
        images: planner.declared(&named.images),
        downloads: planner.declared(&named.downloads),
        default_domain: (settings.parse.domain != Domain::Py)
            .then(|| settings.parse.domain.as_str().to_string()),
        default_role: settings.parse.default_role.role_name().map(str::to_string),
        rst_prolog,
        rst_epilog,
        diagrams: named.diagrams,
        jinja: options.jinja || settings.parse.jinja.is_some(),
        entity_schema,
        parse_config,
        config: SITE_CONFIG_FILE.to_string(),
        py_modindex: facts.py_modindex && py_modules,
        search,
    };
    create(BUILD_FILE, build.render());
    let site = site_settings(&facts, settings, &package, project.root_doc());
    create(SITE_CONFIG_FILE, site.render());
    if let Some(file) = module_file(module, &root, &facts) {
        files.push(file);
    }
    Some(MigrationPlan {
        files,
        findings: planner.findings,
    })
}

/// The files that the documents of a project name, absolute.
#[derive(Debug, Default)]
struct NamedFiles {
    /// Those their parses read.
    reads: BTreeSet<PathBuf>,
    images: BTreeSet<PathBuf>,
    downloads: BTreeSet<PathBuf>,
    /// Those of every kind that the build refuses, since their paths lead above
    /// the workspace.
    refused: BTreeSet<PathBuf>,
    /// Whether a document draws a diagram.
    diagrams: bool,
}

impl NamedFiles {
    /// Adds all that the document `indexed` of the project `model` names.
    fn add_all_of(&mut self, indexed: &IndexedDocument, model: &ProjectModel) {
        self.reads.extend(indexed.reads.iter().cloned());
        self.refused.extend(indexed.refused_reads.iter().cloned());
        for path in &indexed.required.images {
            self.add(path, model, |named| &mut named.images);
        }
        for path in &indexed.required.downloads {
            self.add(path, model, |named| &mut named.downloads);
        }
        // The index has the files below the source root that a plain link names.
        // Such a link to no file is as broken as any other.
        for path in &indexed.required.links {
            if path.starts_with("..") && model.source_root.join(path).is_file() {
                self.add(path, model, |named| &mut named.downloads);
            }
        }
        self.diagrams |= indexed.required.diagrams;
    }

    /// Adds the file at `path`, from the source root of `model`, to those of its
    /// kind, or to the refused ones.
    fn add(
        &mut self,
        path: &Path,
        model: &ProjectModel,
        of_kind: impl Fn(&mut Self) -> &mut BTreeSet<PathBuf>,
    ) {
        if let Some(file) = model.file_at(path) {
            of_kind(self).insert(file);
        } else {
            let on_disk = normalize_path(&model.source_root.join(path));
            self.refused.insert(on_disk);
        }
    }
}

/// Whether the project has documents in Markdown, by its settings.
fn reads_markdown(settings: &ProjectSettings) -> bool {
    let mut suffixes = settings.source_suffixes.iter();
    suffixes.any(|suffix| suffix.format == SourceFormat::Markdown)
}

/// That the written `unprefixed_types` lets roles find types which the project
/// disables for them, when it has some to disable but Sphinx's own default.
fn enabled_types(
    conf: &Path,
    settings: &ProjectSettings,
    module: &ModuleReading,
) -> Option<MigrationFinding> {
    let mut types = settings.unprefixed_types.disabled_of_sphinx();
    types.retain(|disabled| !DEFAULT_DISABLED_REFTYPES.contains(&disabled.as_str()));
    let is_concerned =
        reads_markdown(settings) && !settings.intersphinx.entries.is_empty() && !types.is_empty();
    is_concerned.then(|| MigrationFinding::EnabledTypes {
        types,
        path: conf.to_path_buf(),
        line: line_of(module, "intersphinx_disabled_reftypes"),
    })
}

/// The site settings `conf.py` sets, its root document named from the
/// workspace's root as the build names it.
fn site_settings(
    facts: &ConfFacts,
    settings: &ProjectSettings,
    package: &str,
    root_doc: &str,
) -> SiteSettings {
    SiteSettings {
        project: facts.project.clone(),
        version: facts.version.clone(),
        root_doc: if package.is_empty() {
            root_doc.to_string()
        } else {
            format!("{package}/{root_doc}")
        },
        numfig: settings.numfig,
        numfig_secnum_depth: settings.numfig_secnum_depth,
        language: settings.language.clone(),
        highlight_language: settings.highlight_language.clone(),
        pep_base_url: facts.pep_base_url.clone(),
        rfc_base_url: facts.rfc_base_url.clone(),
        modindex_common_prefix: facts.modindex_common_prefix.clone(),
        // Of no use to a project that links into no other site, and no default
        // of Sphinx's that its `rinx.toml` would have to keep.
        unprefixed_types: if settings.intersphinx.entries.is_empty() {
            Vec::new()
        } else if reads_markdown(settings) {
            // One list is for roles and Markdown links here, and in Sphinx these
            // links find every type.
            UnprefixedTypes::not_disabled::<&str>(&[]).spelled_out()
        } else {
            settings.unprefixed_types.spelled_out()
        },
    }
}

/// What the migration writes of the Bazel module: the dependency on rinx
/// appended to the enclosing `module` when it lacks one, or a module of its
/// own at `root` when there is none.
fn module_file(module: Option<PathBuf>, root: &Path, facts: &ConfFacts) -> Option<PlannedFile> {
    let Some(module) = module else {
        return Some(PlannedFile {
            path: root.join(MODULE_FILE),
            content: PlannedContent::Create(new_module(facts.project.as_deref())),
        });
    };
    let text = fs::read_to_string(&module).unwrap_or_default();
    (!depends_on_rinx(&text)).then(|| PlannedFile {
        content: PlannedContent::Append(appended_dependency(&text)),
        path: module,
    })
}

/// `file`, or its name without the suffix in a project whose documents
/// `is_document` says have that suffix.
fn splice_file(file: &str, is_document: impl Fn(&Path) -> bool) -> &str {
    match file.split_once('.') {
        Some((stem, _)) if is_document(Path::new(file)) => stem,
        _ => file,
    }
}

fn with_final_newline(text: &str) -> String {
    if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

/// Sorts the files a project's documents name into what its package can
/// declare, reporting the rest.
struct Planner<'a> {
    root: &'a Path,
    /// The root of the Bazel workspace that holds `root`.
    workspace: &'a Path,
    listing: &'a PackageListing,
    findings: Vec<MigrationFinding>,
    /// The file that is each document so far, by its name without a suffix.
    docnames: BTreeMap<String, PathBuf>,
    /// The documents whose files the build knows under no format, by their
    /// suffix and the one it has for them.
    renamed: BTreeMap<(String, SourceFormat), Vec<PathBuf>>,
}

/// What becomes of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Placement {
    /// The library has it in `srcs` as this.
    Library(String),
    /// The library cannot hold it yet, for a reason that is reported.
    Left,
    /// Another file is the document, which is reported.
    Double,
}

impl Planner<'_> {
    /// What becomes of the document at `path`, whose name ends as `source` says.
    fn document(&mut self, path: &Path, source: &SourceSuffix) -> Placement {
        let Some(relative) = relative_to(path, self.root) else {
            return Placement::Left;
        };
        if self.listing.in_subpackage(&relative) {
            self.findings.push(MigrationFinding::InSubpackage {
                path: path.to_path_buf(),
            });
            return Placement::Left;
        }
        if SourceFormat::of_path(&relative) != Some(source.format) {
            let suffix = (source.suffix.clone(), source.format);
            let documents = self.renamed.entry(suffix).or_default();
            documents.push(path.to_path_buf());
            return Placement::Left;
        }
        // The documents come in the order of their names, as in Sphinx, which
        // reads the first.
        let docname = SourceFormat::docname(&relative).to_string();
        match self.docnames.entry(docname) {
            Entry::Occupied(used) => {
                self.findings.push(MigrationFinding::SameDocument {
                    path: path.to_path_buf(),
                    used: used.get().clone(),
                });
                Placement::Double
            }
            Entry::Vacant(place) => {
                place.insert(path.to_path_buf());
                Placement::Library(relative)
            }
        }
    }

    /// Reports the documents to rename, once for each suffix.
    fn report_renamed(&mut self) {
        for ((suffix, format), documents) in std::mem::take(&mut self.renamed) {
            self.findings.push(MigrationFinding::UnsupportedSuffix {
                suffix,
                rename_to: format.suffix().to_string(),
                documents,
            });
        }
    }

    /// Each of `paths`, absolute, as the library declares it — those it
    /// cannot left out and reported.
    fn declared(&mut self, paths: &BTreeSet<PathBuf>) -> Vec<String> {
        let mut declared = Vec::new();
        for path in paths {
            let finding = match relative_to(path, self.root) {
                _ if !path.is_file() => MigrationFinding::MissingFile { path: path.clone() },
                None => MigrationFinding::OutsideSourceRoot {
                    path: path.clone(),
                    label: exported_file(path, self.workspace),
                },
                Some(relative) if self.listing.in_subpackage(&relative) => {
                    MigrationFinding::InSubpackage { path: path.clone() }
                }
                Some(relative) => {
                    declared.push(relative);
                    continue;
                }
            };
            self.report_once(finding);
        }
        declared.sort();
        declared
    }

    /// Reports each of `paths`, absolute, that a document names by a path which
    /// the build refuses, since it leads above the workspace.
    fn report_refused(&mut self, paths: &BTreeSet<PathBuf>) {
        for path in paths {
            let path = path.clone();
            self.report_once(if path.is_file() {
                MigrationFinding::OutsideSourceRoot { path, label: None }
            } else {
                MigrationFinding::MissingFile { path }
            });
        }
    }

    /// Adds `finding`, unless it is there already.
    fn report_once(&mut self, finding: MigrationFinding) {
        if !self.findings.contains(&finding) {
            self.findings.push(finding);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parser_config_text_names_only_what_is_turned_off() {
        // Given
        let on = ParserConfig::default();
        let off = ParserConfig {
            add_function_parentheses: false,
            ..ParserConfig::default()
        };

        // When / Then
        assert_eq!(parser_config_text(&on, Table::new()), "");
        assert_eq!(
            parser_config_text(&off, Table::new()),
            "add_function_parentheses = false\n"
        );
        assert_eq!(
            parser_config_text(&off, "heading_anchors = 2".parse().unwrap()),
            "add_function_parentheses = false\n\n[myst]\nheading_anchors = 2\n"
        );
    }

    #[test]
    fn test_conf_findings_name_the_line_of_what_only_a_migration_reads() {
        // Given
        let module = read_module("\nversion = find()\n");

        let place = module.binding("version").map(|binding| binding.target);
        let unread = [("version", None), ("hidden", None), ("item", place)];
        let unread = unread.map(|(setting, item)| UnreadFact {
            setting: setting.to_string(),
            item,
        });

        // When
        let findings = conf_findings(Path::new("/x/conf.py"), &[], &unread, &module);

        // Then — `hidden` came from running conf.py
        let lines: Vec<Option<u32>> = findings
            .iter()
            .map(|finding| match finding {
                MigrationFinding::UnreadSetting { line, .. } => *line,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(lines, [Some(2), None, Some(2)]);
        assert_eq!(line_of(&module, "hidden"), None);
    }

    #[test]
    fn test_document_on_the_search_page_is_one_at_the_workspace_root() {
        // Given
        let documents = |names: &[&str]| names.iter().map(|name| (*name).to_string()).collect();
        let root_search = documents(&["index.rst", "search.rst"]);

        // When / Then
        assert_eq!(
            document_on_the_search_page(&root_search, ""),
            Some("search.rst")
        );
        assert_eq!(document_on_the_search_page(&root_search, "docs"), None);
        assert_eq!(
            document_on_the_search_page(&documents(&["guide/search.rst"]), ""),
            None
        );
    }

    #[test]
    fn test_splice_file_has_no_suffix_that_documents_have() {
        // Given / When / Then
        assert_eq!(splice_file(PROLOG_FILE, |_| false), "rst_prolog.txt");
        assert_eq!(splice_file(PROLOG_FILE, |_| true), "rst_prolog");
    }

    #[test]
    fn test_with_final_newline_ends_the_text_with_one_newline() {
        // When / Then
        assert_eq!(with_final_newline("a"), "a\n");
        assert_eq!(with_final_newline("a\n"), "a\n");
    }

    #[test]
    fn test_module_file_creates_a_module_where_there_is_none() {
        // Given
        let root = std::env::temp_dir().join("rinx_lsp_plan_no_module");

        // When
        let file = module_file(None, &root, &ConfFacts::default()).expect("a module");

        // Then
        assert_eq!(file.path, root.join(MODULE_FILE));
        assert!(matches!(file.content, PlannedContent::Create(_)));
    }

    #[test]
    fn test_site_settings_name_the_root_document_from_the_workspace_root() {
        // Given
        let settings = crate::project::ProjectSettings::default();

        // When
        let nested = site_settings(&ConfFacts::default(), &settings, "Doc", "contents");
        let rooted = site_settings(&ConfFacts::default(), &settings, "", "index");

        // Then
        assert_eq!(nested.root_doc, "Doc/contents");
        assert_eq!(rooted.root_doc, "index");
    }
}
