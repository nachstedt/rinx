//! What the server knows about one project: where its sources are, and how
//! they are parsed, indexed and rendered (ADR-038 §2).
//!
//! Every feature reads a [`ProjectModel`] and none asks which source built
//! it: a folder with no configuration, a Sphinx project read from its
//! `conf.py` and a `rinx_site` described by its Bazel manifest differ only in
//! their settings.
//!
//! The one structural difference is [`Membership`]: a folder's or a Sphinx
//! project's documents are the files its rules match, all parsed alike, while
//! a Bazel project's are exactly the files its libraries list, each parsed
//! with its own library's settings.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rinx_analyzer::{IndexSettings, duplicate_docname};
use rinx_ast::{
    Diagnostic, Domain, Namespace, ResolvedLanguage, SiteModule, SourceFormat, normalize_path,
};
use rinx_entity::{EntitySchema, ImportKey};
use rinx_index::{DomainIndex, UnprefixedTypes};
use rinx_parser::{DefaultRole, ParserConfig};
use rinx_renderer::config::{SiteConfig, SiteLanguage};
use unicode_normalization::UnicodeNormalization;

use crate::files::DeclaredReads;

use super::conf_facts::ConfFacts;
use super::declarations::BuildDeclarations;
use super::exclusion::Exclusion;
use super::intersphinx::IntersphinxSettings;
use super::source_suffix::SourceSuffix;
use super::strictness::Strictness;

/// Where a project's configuration comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectSource {
    /// A workspace folder, or what of it lies outside every `conf.py`: no
    /// configuration, so every `.rst` file is a document, and no file in
    /// Markdown, which a README is as well.
    Folder,
    /// A Sphinx project, configured by the `conf.py` at `conf`.
    SphinxConf { conf: PathBuf },
    /// A `rinx_site`, named by its label (`//docs:site`) and described by
    /// the manifest its `lsp_manifest` output group wrote at `manifest`.
    Bazel { site: String, manifest: PathBuf },
}

/// Text parsed with every document — `rst_prolog` or `rst_epilog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    /// The file it was read from, which its diagnostics name — or `None`
    /// for a `conf.py` string, which names none.
    pub file: Option<PathBuf>,
    /// The text, as read when the project was.
    pub text: String,
}

impl Splice {
    /// Text that comes from no file — a `conf.py` string.
    #[must_use]
    pub fn unnamed(text: String) -> Self {
        Self { file: None, text }
    }
}

/// How one project's documents are found, parsed, indexed and rendered.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectModel {
    /// The directory documents are named relative to: the folder, or the
    /// directory holding `conf.py`.
    pub source_root: PathBuf,
    pub source: ProjectSource,
    pub settings: ProjectSettings,
}

/// What a document's parse is configured with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseSettings {
    /// The domain of an unqualified directive or role — `primary_domain`.
    pub domain: Domain,
    /// The role a bare `` `text` `` is read as — `default_role`.
    pub default_role: DefaultRole,
    /// The text parsed at the start of every document — `rst_prolog`.
    pub prolog: Option<Splice>,
    /// The text parsed at the end of every document — `rst_epilog`.
    pub epilog: Option<Splice>,
    /// What the project's `rinx_parser.toml` tells the parser: a Bazel
    /// library's `parse_config`, else the file beside `conf.py`, else what
    /// `conf.py` itself sets of it.
    pub config: ParserConfig,
    /// The entity vocabulary documents are parsed against — converted from
    /// the project's sphinx-needs configuration. Shared, since every parse
    /// and the project's index read the one schema.
    pub schema: Arc<EntitySchema>,
    /// The names a `.. needimport::` may write for a file, each resolved to
    /// its path and the file that path is written in — `needs_import_keys`.
    pub import_keys: BTreeMap<String, ImportKey>,
    /// The only files a directive may read, when the build declares them —
    /// a library's `parse_data` — and `None` when any file may be.
    pub parse_data: Option<DeclaredReads>,
    /// The names a Jinja template may read, when the document is rendered as
    /// one before it is parsed — a Bazel library's `jinja_context`, given
    /// `jinja = True` — and `None` when it is not: always outside a Bazel
    /// project, since a `source-read` hook cannot be seen (ADR-038 §5).
    pub jinja: Option<Vec<(String, String)>>,
    /// Above which directory no file that a document names is read.
    pub limit: SourceLimit,
    /// The module whose files are at the source root, which a path may name, where
    /// there is a build.
    pub site_module: SiteModule,
    /// What the document's names belong to, which a library sets; without a name
    /// outside a Bazel project.
    pub namespace: Namespace,
    /// What the document's library declared, whose absence fails the build
    /// — `None` outside a Bazel project, which declares nothing.
    pub declarations: Option<BuildDeclarations>,
}

impl Default for ParseSettings {
    /// The build's own defaults, which are Sphinx's.
    fn default() -> Self {
        Self {
            domain: Domain::Py,
            default_role: DefaultRole::TITLE_REFERENCE,
            prolog: None,
            epilog: None,
            config: ParserConfig::default(),
            schema: Arc::new(EntitySchema::empty()),
            import_keys: BTreeMap::new(),
            parse_data: None,
            jinja: None,
            limit: SourceLimit::SourceRoot,
            site_module: SiteModule::NoBuild,
            namespace: Namespace::UNNAMED,
            declarations: None,
        }
    }
}

/// How a project's pages look in the preview: the template and stylesheet
/// a `rinx_site` names, else the build's defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Presentation {
    /// The page template — a `rinx_site`'s `template`.
    pub template: PageFile,
    /// The stylesheet — a `rinx_site`'s `css`.
    pub stylesheet: PageFile,
    /// The per-type entity templates — a `rinx_site`'s `entity_templates`,
    /// absolute.
    pub entity_templates: Vec<PathBuf>,
}

/// One file of a [`Presentation`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PageFile {
    /// The one `rinx_site` uses when it names none.
    #[default]
    Builtin,
    /// The file at this absolute path, read whenever a page is rendered, so
    /// an edit shows on the next one.
    File(PathBuf),
}

/// One `rinx_library` of a Bazel project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryModel {
    /// Its label, as the build file names it.
    pub label: String,
    /// The labels of the libraries in its `deps`, as the build file names
    /// them.
    pub deps: Vec<String>,
    /// Every document it lists, by name — including those another site
    /// claimed, which the [`Listing`] leaves out, since a toctree naming one
    /// still needs this library in its `deps`.
    pub documents: BTreeSet<String>,
    /// How its documents are parsed.
    pub parse: ParseSettings,
}

/// Which files under a project's source root are its documents.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Membership {
    /// Every file with a source suffix its exclusion leaves — a folder's or
    /// a Sphinx project's rule, with one [`ParseSettings`] for all.
    #[default]
    Matched,
    /// Exactly the files listed — a Bazel project's `srcs`.
    Listed(Listing),
}

/// The documents a Bazel project's libraries list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    documents: BTreeMap<String, ListedDocument>,
    names: BTreeMap<PathBuf, String>,
}

/// One listed document: its file, and the library listing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedDocument {
    pub path: PathBuf,
    /// Its library's index in [`ProjectSettings::libraries`].
    pub library: usize,
}

impl Listing {
    /// Lists the document `doc_path`, the file at `path`, as one of
    /// `library`'s — unless a document of that name or that file is listed
    /// already, returning whether it was.
    pub fn insert(&mut self, doc_path: String, path: PathBuf, library: usize) -> bool {
        if self.documents.contains_key(&doc_path) || self.names.contains_key(&path) {
            return false;
        }
        self.names.insert(path.clone(), doc_path.clone());
        self.documents
            .insert(doc_path, ListedDocument { path, library });
        true
    }

    /// The listed document of the name `doc_path`.
    #[must_use]
    pub fn get(&self, doc_path: &str) -> Option<&ListedDocument> {
        self.documents.get(doc_path)
    }

    /// The name of the listed document at `path`.
    #[must_use]
    pub fn name_of(&self, path: &Path) -> Option<&str> {
        self.names.get(path).map(String::as_str)
    }

    /// Keeps only the documents whose name `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.documents.retain(|doc_path, _| keep(doc_path));
        let documents = &self.documents;
        self.names
            .retain(|_, doc_path| documents.contains_key(doc_path.as_str()));
    }

    /// Whether the file at `path` is listed.
    #[must_use]
    pub fn lists(&self, path: &Path) -> bool {
        self.names.contains_key(path)
    }
}

/// A project's settings, each defaulting to Sphinx's default.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectSettings {
    /// The root document's name, without a suffix — `root_doc`.
    pub root_doc: String,
    /// The file suffixes of documents, each with its format, in the order a
    /// name is tried against them — `source_suffix`.
    pub source_suffixes: Vec<SourceSuffix>,
    /// Which files under the root are considered.
    pub exclusion: Exclusion,
    /// How a document is parsed when no library says otherwise — every
    /// document, unless the [`Membership`] is listed. Its schema is the
    /// project's, which its index and every render read.
    pub parse: ParseSettings,
    /// Which files are documents.
    pub membership: Membership,
    /// The libraries a listed document's [`ListedDocument::library`]
    /// indexes; empty otherwise.
    pub libraries: Vec<LibraryModel>,
    /// The site configuration the build renders with, when the project
    /// declares one — a `rinx_site`'s `rinx.toml`; otherwise it is made of
    /// the settings here.
    pub site: Option<SiteConfig>,
    /// The template and stylesheet the project's pages are previewed with.
    pub presentation: Presentation,
    /// Whether captioned figures, tables and code blocks are numbered.
    pub numfig: bool,
    /// How many section-number components a `numfig` number starts with.
    pub numfig_secnum_depth: usize,
    /// The language a code block with none of its own is highlighted as.
    pub highlight_language: ResolvedLanguage,
    /// The language the documents are written in.
    pub language: SiteLanguage,
    /// How findings are reported, by what the declared `extensions` explain.
    pub strictness: Strictness,
    /// Whether a broken reference fails the build — a `rinx_site`'s
    /// `strict_links`; never otherwise.
    pub strict_links: bool,
    /// The other sites the project links into — `intersphinx_mapping`.
    pub intersphinx: IntersphinxSettings,
    /// The types a reference finds there without naming the site — a
    /// `rinx_site`'s `unprefixed_types`, or all that
    /// `intersphinx_disabled_reftypes` leaves.
    pub unprefixed_types: UnprefixedTypes,
    /// The domain index pages the site writes, which `:ref:` may name — a
    /// `rinx_site`'s `domain_indices`; none otherwise.
    pub domain_indices: BTreeSet<DomainIndex>,
    /// Whether the site has a search page, which `:ref:` may name — a
    /// `rinx_site`'s `search`; always otherwise, as Sphinx writes one and so
    /// does a `rinx_site` that says nothing.
    pub search: bool,
    /// The files besides `conf.py` the project's configuration was read
    /// from — the `ubproject.toml` and `schemas.json` of sphinx-needs — so
    /// a change to one is a change of configuration.
    pub config_files: Vec<PathBuf>,
    /// What a migration carries from `conf.py` beyond the settings above —
    /// for a Sphinx project only.
    pub conf_facts: Option<ConfFacts>,
}

/// Sphinx's default root document.
pub(crate) const DEFAULT_ROOT_DOC: &str = "index";

impl Default for ProjectSettings {
    /// A folder with no configuration: every file under it with Sphinx's
    /// default source suffix, reStructuredText's, parsed,
    /// indexed and rendered with Sphinx's defaults.
    fn default() -> Self {
        Self {
            root_doc: DEFAULT_ROOT_DOC.to_string(),
            source_suffixes: vec![SourceSuffix::canonical(SourceFormat::Rst)],
            exclusion: Exclusion::none(),
            parse: ParseSettings::default(),
            membership: Membership::Matched,
            libraries: Vec::new(),
            site: None,
            presentation: Presentation::default(),
            numfig: false,
            numfig_secnum_depth: rinx_index::DEFAULT_NUMFIG_SECNUM_DEPTH,
            highlight_language: ResolvedLanguage::default(),
            language: SiteLanguage::default(),
            strictness: Strictness::default(),
            strict_links: false,
            intersphinx: IntersphinxSettings::default(),
            unprefixed_types: UnprefixedTypes::default(),
            domain_indices: BTreeSet::new(),
            search: true,
            config_files: Vec::new(),
            conf_facts: None,
        }
    }
}

/// The directory above which a build reads no file that a document names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SourceLimit {
    /// The project's source root, which is that of the build.
    #[default]
    SourceRoot,
    /// This directory, at or above the source root, for a project that no build
    /// describes yet: the root its build would have.
    Directory(PathBuf),
    /// Nothing says where the source root of a build would be, so each path leads
    /// where it does on the disk.
    Unknown,
}

impl SourceLimit {
    /// The directory, for a project at `source_root` — `None` where it is unknown.
    #[must_use]
    pub fn directory<'a>(&'a self, source_root: Option<&'a Path>) -> Option<&'a Path> {
        match self {
            Self::SourceRoot => source_root,
            Self::Directory(directory) => Some(directory),
            Self::Unknown => None,
        }
    }

    /// The file at `path` from `source_root`, or `None` when the path leads above
    /// the limit.
    #[must_use]
    pub fn file_at(&self, path: &Path, source_root: &Path) -> Option<PathBuf> {
        let Some(limit) = self.directory(Some(source_root)) else {
            return Some(normalize_path(&source_root.join(path)));
        };
        let from_limit = source_root.strip_prefix(limit).ok()?.join(path);
        let from_limit = normalize_path(&from_limit);
        (!from_limit.starts_with("..")).then(|| limit.join(from_limit))
    }
}

impl ProjectModel {
    /// Whether a build says which files the project has, so that the disk has no
    /// say in it.
    #[must_use]
    pub fn declares_files(&self) -> bool {
        let mut libraries = self.settings.libraries.iter();
        libraries.any(|library| library.parse.declarations.is_some())
    }

    /// Whether the project serves the file at `path`, from the source root, for
    /// download: when the build declares it, or where no build describes the
    /// project, when `is_file` says that there is one.
    #[must_use]
    pub fn serves_download(&self, path: &str, is_file: impl Fn(&Path) -> bool) -> bool {
        if !self.declares_files() {
            return self
                .file_at(Path::new(path))
                .is_some_and(|file| is_file(&file));
        }
        let libraries = self.settings.libraries.iter();
        let mut declarations = libraries.filter_map(|library| library.parse.declarations.as_ref());
        declarations.any(|declared| declared.bundled.downloads.contains(Path::new(path)))
    }

    /// The file at `path` from the source root, above which a path starting
    /// with `..` leads — or `None` where the build gets no file: above the
    /// [`SourceLimit`].
    #[must_use]
    pub fn file_at(&self, path: &Path) -> Option<PathBuf> {
        let mut libraries = self.settings.libraries.iter();
        // What the site bundles is the same for each of its libraries.
        libraries
            .find_map(|library| library.parse.declarations.as_ref())
            .and_then(|declared| declared.bundled.locations.get(path).cloned())
            .or_else(|| self.settings.parse.limit.file_at(path, &self.source_root))
    }

    /// The project of a folder with no configuration, at `root`.
    #[must_use]
    pub fn folder(root: PathBuf) -> Self {
        Self {
            source_root: root,
            source: ProjectSource::Folder,
            settings: ProjectSettings::default(),
        }
    }

    /// The name the build gives the document at `path` — its path relative
    /// to the source root, `/`-separated, its suffix replaced by its
    /// format's — or `None` when `path` is no document of this project:
    /// outside the root, inside a hidden or an excluded directory, excluded
    /// itself, or without a source suffix.
    ///
    /// The name ends in the canonical suffix whatever the file's, since that
    /// is what tells every later phase the format; [`Self::source_path`] goes
    /// back.
    #[must_use]
    pub fn doc_path_of(&self, path: &Path) -> Option<String> {
        if let Membership::Listed(listing) = &self.settings.membership {
            return listing.name_of(path).map(str::to_string);
        }
        let components = relative_names(&self.source_root, path)?;
        let (file, directories) = components.split_last()?;
        let mut directory = String::new();
        for component in directories {
            if component.starts_with('.') {
                return None;
            }
            if !directory.is_empty() {
                directory.push('/');
            }
            directory.push_str(component);
            if self.settings.exclusion.excludes_directory(&directory) {
                return None;
            }
        }
        let relative = components.join("/");
        if !self.settings.exclusion.considers_file(&relative) {
            return None;
        }
        let (stem, suffix) = self.split_suffix(file)?;
        Some(suffix.format.path_of(&if directory.is_empty() {
            stem.to_string()
        } else {
            format!("{directory}/{stem}")
        }))
    }

    /// Whether the walk enters the directory at `directory`: under the root,
    /// with no hidden or excluded directory on the way, itself included. A
    /// project listing its documents is never walked.
    #[must_use]
    pub fn enters(&self, directory: &Path) -> bool {
        if matches!(self.settings.membership, Membership::Listed(_)) {
            return false;
        }
        let Some(names) = relative_names(&self.source_root, directory) else {
            return false;
        };
        let mut walked = String::new();
        for name in names {
            if name.starts_with('.') {
                return false;
            }
            if !walked.is_empty() {
                walked.push('/');
            }
            walked.push_str(&name);
            if self.settings.exclusion.excludes_directory(&walked) {
                return false;
            }
        }
        true
    }

    /// The file name `file` without the first source suffix it ends with,
    /// as Sphinx's `Project.path2doc` tries them, and that suffix; `None`
    /// without one.
    fn split_suffix<'a>(&self, file: &'a str) -> Option<(&'a str, &SourceSuffix)> {
        let mut suffixes = self.settings.source_suffixes.iter();
        suffixes
            .find_map(|it| Some((file.strip_suffix(it.suffix.as_str())?, it)))
            .filter(|(stem, _)| !stem.is_empty())
    }

    /// Whether the file at `path` is Markdown that this Sphinx project does not
    /// exclude, but reads no Markdown.
    #[must_use]
    pub fn leaves_markdown_unread(&self, path: &Path) -> bool {
        let is_markdown = |suffix: &SourceSuffix| suffix.format == SourceFormat::Markdown;
        matches!(self.source, ProjectSource::SphinxConf { .. })
            && !self.settings.source_suffixes.iter().any(is_markdown)
            && path.extension().is_some_and(|extension| extension == "md")
            && relative_names(&self.source_root, path)
                .is_some_and(|names| self.settings.exclusion.considers_file(&names.join("/")))
    }

    /// The source suffix that makes the file at `path` a document.
    #[must_use]
    pub fn source_suffix_of(&self, path: &Path) -> Option<&SourceSuffix> {
        let (_, suffix) = self.split_suffix(path.file_name()?.to_str()?)?;
        Some(suffix)
    }

    /// The other files that are the same document as the one at `path`: beside
    /// it, called the same but for a source suffix, and there as `is_file`
    /// says. All of them would be written to one page.
    ///
    /// None in a project that lists its documents, where the build has refused
    /// such a pair.
    #[must_use]
    pub fn files_of_same_docname(
        &self,
        path: &Path,
        is_file: impl Fn(&Path) -> bool,
    ) -> Vec<PathBuf> {
        if matches!(self.settings.membership, Membership::Listed(_))
            || self.doc_path_of(path).is_none()
        {
            return Vec::new();
        }
        let name = path.file_name().and_then(|name| name.to_str());
        let Some((stem, _)) = name.and_then(|name| self.split_suffix(name)) else {
            return Vec::new();
        };
        let suffixes = self.settings.source_suffixes.iter();
        suffixes
            .map(|it| path.with_file_name(format!("{stem}{}", it.suffix)))
            .filter(|other| other != path && is_file(other) && self.doc_path_of(other).is_some())
            .collect()
    }

    /// The failure on each of [`Self::files_of_same_docname`] that the file at
    /// `path` has, which the fold of the documents reports for the formats
    /// alone, and by the names the build would give the files.
    #[must_use]
    pub fn same_docname_failures(
        &self,
        path: &Path,
        is_file: impl Fn(&Path) -> bool,
    ) -> Vec<Diagnostic> {
        let name = |path: &Path| {
            relative_names(&self.source_root, path).map_or_else(String::new, |it| it.join("/"))
        };
        let Some(doc_path) = self.doc_path_of(path) else {
            return Vec::new();
        };
        let others = self.files_of_same_docname(path, is_file);
        let others = others.iter();
        others
            .map(|other| duplicate_docname(&doc_path, &name(path), &name(other)))
            .collect()
    }

    /// Where the document named `doc_path` would be: with the first source
    /// suffix of the format its name says, as Sphinx's `doc2path` places a
    /// document it has not found.
    #[must_use]
    pub fn source_path(&self, doc_path: &str) -> PathBuf {
        if let Membership::Listed(listing) = &self.settings.membership
            && let Some(listed) = listing.get(doc_path)
        {
            return listed.path.clone();
        }
        let stem = SourceFormat::docname(doc_path);
        let format = SourceFormat::of_path(doc_path).unwrap_or(SourceFormat::Rst);
        let suffix = SourceSuffix::first_of(&self.settings.source_suffixes, format);
        let named = format!("{stem}{suffix}");
        named
            .split('/')
            .fold(self.source_root.clone(), |path, component| {
                path.join(component)
            })
    }

    /// The directory with the repository of the document `doc_path`, and the
    /// document's path in it. That is the source root but for a document of
    /// another module, which lies where the build says.
    #[must_use]
    pub fn in_repository<'a>(&self, doc_path: &'a str) -> (PathBuf, &'a str) {
        let (root, inside) = {
            let written_in = self.settings.parse.site_module.written_in(doc_path);
            doc_path.split_at(written_in.repository_root_of(doc_path).len())
        };
        let file = self.source_path(doc_path);
        let directory = file.ancestors().nth(Path::new(inside).components().count());
        match directory {
            Some(directory) if !root.is_empty() && file.ends_with(inside) => {
                (directory.to_path_buf(), inside)
            }
            _ => (self.source_root.clone(), doc_path),
        }
    }

    /// The modules that a path may name, each with the directory of its repository:
    /// those with a document in the project.
    #[must_use]
    pub fn modules(&self) -> BTreeMap<String, PathBuf> {
        let Membership::Listed(listing) = &self.settings.membership else {
            return BTreeMap::new();
        };
        let others = listing.documents.keys().filter_map(|doc_path| {
            let module = rinx_ast::module_of(doc_path)?;
            Some((module.to_string(), self.in_repository(doc_path).0))
        });
        let own = self.settings.parse.site_module.name();
        let own = own.map(|module| (module.as_str().to_string(), self.source_root.clone()));
        others.chain(own).collect()
    }

    /// The configuration the server renders this project's documents with,
    /// `root_doc` being the root document it settled on.
    #[must_use]
    pub fn site_config(&self, root_doc: &str) -> SiteConfig {
        if let Some(site) = &self.settings.site {
            return SiteConfig {
                root_doc: root_doc.to_string(),
                ..site.clone()
            };
        }
        SiteConfig {
            root_doc: root_doc.to_string(),
            numfig: self.settings.numfig,
            numfig_secnum_depth: self.settings.numfig_secnum_depth,
            highlight_language: self.settings.highlight_language.clone(),
            language: self.settings.language.clone(),
            ..SiteConfig::default()
        }
    }

    /// How the document named `doc_path` is parsed: with its library's
    /// settings when one lists it, else with the project's.
    #[must_use]
    pub fn parse_settings(&self, doc_path: Option<&str>) -> &ParseSettings {
        if let Membership::Listed(listing) = &self.settings.membership
            && let Some(listed) = doc_path.and_then(|doc_path| listing.get(doc_path))
            && let Some(library) = self.settings.libraries.get(listed.library)
        {
            return &library.parse;
        }
        &self.settings.parse
    }

    /// Whether this project lists the file at `path` as a document — which
    /// makes it this project's, whatever project's root is nearer.
    #[must_use]
    pub fn lists(&self, path: &Path) -> bool {
        matches!(&self.settings.membership, Membership::Listed(listing) if listing.lists(path))
    }

    /// The settings this project's index is built with, `root_doc` being the
    /// root document it settled on.
    #[must_use]
    pub fn index_settings<'a>(&'a self, root_doc: &'a str) -> IndexSettings<'a> {
        IndexSettings {
            root_doc,
            numfig_secnum_depth: self.settings.numfig_secnum_depth,
            asks_for_root_doc: !matches!(self.source, ProjectSource::Folder),
            unprefixed_types: Some(&self.settings.unprefixed_types),
        }
    }
}

/// The components of `path` below `root`, each normalised to NFC as Sphinx's
/// `get_matching_files` and `path_stabilize` normalise a path before matching
/// it against a pattern and naming a document by it — so a name macOS saved
/// decomposed meets a pattern or toctree entry written composed. `None` when
/// `path` is not under `root`.
fn relative_names(root: &Path, path: &Path) -> Option<Vec<String>> {
    let relative = path.strip_prefix(root).ok()?;
    Some(
        relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().nfc().collect())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::declarations::BundledFiles;
    use rinx_toctree::DeclaredDocuments;

    #[test]
    fn test_a_source_limit_has_no_file_above_it() {
        // Given
        let root = Path::new("/w/docs");
        let (own, unknown) = (SourceLimit::SourceRoot, SourceLimit::Unknown);
        let workspace = SourceLimit::Directory(PathBuf::from("/w"));

        // When / Then
        for (path, limit, expected) in [
            ("a.txt", &own, Some("/w/docs/a.txt")),
            ("../a.txt", &own, None),
            ("../docs/a.txt", &own, None),
            ("../a.txt", &workspace, Some("/w/a.txt")),
            ("../docs/a.txt", &workspace, Some("/w/docs/a.txt")),
            ("../../a.txt", &workspace, None),
            ("../../w/a.txt", &workspace, None),
            ("../../a.txt", &unknown, Some("/a.txt")),
            ("../../../a.txt", &unknown, Some("/a.txt")),
        ] {
            assert_eq!(
                limit.file_at(Path::new(path), root),
                expected.map(PathBuf::from),
                "{path} in {limit:?}"
            );
        }
    }

    #[test]
    fn test_source_suffix_of_is_the_one_the_file_ends_with() {
        // Given
        let mut model = ProjectModel::folder(PathBuf::from("/work"));
        model.settings.source_suffixes = vec![SourceSuffix {
            suffix: ".txt".to_string(),
            format: SourceFormat::Markdown,
        }];

        // When
        let suffix = |path| {
            model
                .source_suffix_of(Path::new(path))
                .map(|it| &*it.suffix)
        };

        // Then
        assert_eq!(suffix("/work/guide/a.txt"), Some(".txt"));
        assert_eq!(suffix("/work/a.md"), None);
    }

    #[test]
    fn test_serves_download_asks_the_disk_only_without_a_build() {
        // Given
        let on_disk = |path: &Path| path == Path::new("/work/there.txt");
        let folder = ProjectModel::folder(PathBuf::from("/work"));
        let library = LibraryModel {
            label: "//:docs".to_string(),
            deps: Vec::new(),
            documents: BTreeSet::new(),
            parse: ParseSettings {
                declarations: Some(BuildDeclarations {
                    toctree_documents: DeclaredDocuments::default(),
                    diagrams: false,
                    bundled: Arc::new(BundledFiles {
                        downloads: [PathBuf::from("declared.txt")].into(),
                        ..BundledFiles::default()
                    }),
                }),
                ..ParseSettings::default()
            },
        };
        let mut built = folder.clone();
        built.settings.libraries = vec![library];

        // When / Then
        assert!(!folder.declares_files());
        assert!(built.declares_files());
        assert!(folder.serves_download("there.txt", on_disk));
        assert!(!folder.serves_download("declared.txt", on_disk));
        assert!(!built.serves_download("there.txt", on_disk));
        assert!(built.serves_download("declared.txt", on_disk));
    }

    fn sphinx(suffixes: &[&str], excluded: &[&str]) -> ProjectModel {
        let excluded: Vec<String> = excluded.iter().map(|p| (*p).to_string()).collect();
        ProjectModel {
            source_root: PathBuf::from("/work/docs"),
            source: ProjectSource::SphinxConf {
                conf: PathBuf::from("/work/docs/conf.py"),
            },
            settings: ProjectSettings {
                source_suffixes: suffixes
                    .iter()
                    .map(|suffix| SourceSuffix {
                        suffix: (*suffix).to_string(),
                        format: if matches!(*suffix, ".md" | ".markdown") {
                            SourceFormat::Markdown
                        } else {
                            SourceFormat::Rst
                        },
                    })
                    .collect(),
                exclusion: Exclusion::sphinx(&excluded, &["**".to_string()]),
                ..ProjectSettings::default()
            },
        }
    }

    #[test]
    fn test_doc_path_of_names_a_document_by_its_path_in_the_root() {
        // Given
        let model = ProjectModel::folder(PathBuf::from("/work/docs"));

        // When / Then
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/guide/setup.rst")),
            Some("guide/setup.rst".to_string())
        );
        assert_eq!(model.doc_path_of(Path::new("/elsewhere/setup.rst")), None);
        assert_eq!(model.doc_path_of(Path::new("/work/docs/data.csv")), None);
        assert_eq!(model.doc_path_of(Path::new("/work/docs/.venv/x.rst")), None);
        assert_eq!(model.doc_path_of(Path::new("/work/docs/.rst")), None);
    }

    #[test]
    fn test_a_document_has_the_canonical_suffix_of_its_format() {
        // Given
        let model = sphinx(&[".txt", ".rst", ".markdown", ".md"], &[]);
        let path = |name: &str| Path::new("/work/docs").join(name);

        for (file, doc_path) in [
            ("a.txt", "a.rst"),
            ("a.rst", "a.rst"),
            ("b/a.markdown", "b/a.md"),
            ("a.md", "a.md"),
        ] {
            // When / Then
            assert_eq!(model.doc_path_of(&path(file)).as_deref(), Some(doc_path));
        }
        assert_eq!(model.source_path("a.rst"), path("a.txt"));
        assert_eq!(model.source_path("b/a.md"), path("b/a.markdown"));
    }

    #[test]
    fn test_files_of_same_docname_are_beside_it_and_documents() {
        // Given — `a` as four files, one of them excluded
        let model = sphinx(&[".rst", ".txt", ".md"], &["a.txt"]);
        let is_file = |path: &Path| path.file_stem().is_some_and(|stem| stem == "a");
        let path = |name: &str| Path::new("/work/docs").join(name);

        // When
        let of = |name: &str| model.files_of_same_docname(&path(name), is_file);
        let failures = model.same_docname_failures(&path("a.md"), is_file);

        // Then
        assert_eq!(of("a.rst"), [path("a.md")]);
        assert_eq!(of("a.md"), [path("a.rst")]);
        for name in ["a.txt", "a.png", "b.rst", ".md"] {
            assert_eq!(of(name), Vec::<PathBuf>::new(), "{name}");
        }
        let messages: Vec<_> = failures.iter().map(|it| it.message.as_str()).collect();
        assert_eq!(
            messages,
            ["Documents 'a.md' and 'a.rst' would both be written to 'a.html'; rename one of them."]
        );
    }

    #[test]
    fn test_doc_path_of_refuses_an_excluded_file_or_directory() {
        // Given
        let model = sphinx(&[".rst"], &["includes/*.rst", "_build"]);

        // When / Then
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/includes/a.rst")),
            None
        );
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/_build/html/x.rst")),
            None
        );
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/includes/deeper/a.rst")),
            Some("includes/deeper/a.rst".to_string())
        );
    }

    #[test]
    fn test_doc_path_of_names_every_suffix_as_rst() {
        // Given
        let model = sphinx(&[".rst", ".txt"], &[]);

        // When / Then
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/intro.txt")),
            Some("intro.rst".to_string())
        );
        assert_eq!(model.doc_path_of(Path::new("/work/docs/intro.md")), None);
    }

    #[test]
    fn test_doc_path_of_tries_the_suffixes_in_order() {
        // Given — a longer suffix first, as Sphinx tries them in order
        let model = sphinx(&[".en.rst", ".rst"], &[]);

        // When / Then
        assert_eq!(
            model.doc_path_of(Path::new("/work/docs/intro.en.rst")),
            Some("intro.rst".to_string())
        );
    }

    #[test]
    fn test_enters_refuses_a_hidden_an_excluded_or_an_outside_directory() {
        // Given
        let model = sphinx(&[".rst"], &["_build"]);

        // When / Then
        assert!(model.enters(Path::new("/work/docs")));
        assert!(model.enters(Path::new("/work/docs/guide/deep")));
        assert!(!model.enters(Path::new("/work/docs/_build/html")));
        assert!(!model.enters(Path::new("/work/docs/.venv")));
        assert!(!model.enters(Path::new("/elsewhere")));
    }

    /// `café` spelt decomposed, as macOS often saves a file name: `e`
    /// followed by a combining acute accent.
    const CAFE_NFD: &str = "cafe\u{301}";

    #[test]
    fn test_relative_names_normalises_every_component_to_nfc() {
        // Given
        let root = Path::new("/work/docs");
        let path = PathBuf::from(format!("/work/docs/{CAFE_NFD}/the\u{301}.rst"));

        // When
        let names = relative_names(root, &path);

        // Then
        assert_eq!(
            names,
            Some(vec!["caf\u{e9}".to_string(), "th\u{e9}.rst".to_string()])
        );
        assert_eq!(relative_names(root, Path::new("/elsewhere/a.rst")), None);
    }

    #[test]
    fn test_doc_path_of_names_a_decomposed_file_in_nfc() {
        // Given
        let model = ProjectModel::folder(PathBuf::from("/work/docs"));
        let path = PathBuf::from(format!("/work/docs/{CAFE_NFD}/the\u{301}.rst"));

        // When
        let doc_path = model.doc_path_of(&path);

        // Then — the name Sphinx's `path_stabilize` gives it
        assert_eq!(doc_path, Some("caf\u{e9}/th\u{e9}.rst".to_string()));
    }

    #[test]
    fn test_doc_path_of_excludes_a_decomposed_file_by_a_composed_pattern() {
        // Given — `exclude_patterns = ['café.rst', 'café/*']` written in NFC
        let model = sphinx(&[".rst"], &["caf\u{e9}.rst", "caf\u{e9}"]);

        // When / Then
        assert_eq!(
            model.doc_path_of(&PathBuf::from(format!("/work/docs/{CAFE_NFD}.rst"))),
            None
        );
        assert_eq!(
            model.doc_path_of(&PathBuf::from(format!("/work/docs/{CAFE_NFD}/a.rst"))),
            None
        );
    }

    #[test]
    fn test_enters_refuses_a_decomposed_directory_a_composed_pattern_excludes() {
        // Given
        let model = sphinx(&[".rst"], &["caf\u{e9}"]);

        // When
        let enters = model.enters(&PathBuf::from(format!("/work/docs/{CAFE_NFD}")));

        // Then
        assert!(!enters);
    }

    #[test]
    fn test_source_path_places_a_name_under_the_first_suffix() {
        // Given
        let model = sphinx(&[".txt", ".rst"], &[]);

        // When / Then
        assert_eq!(
            model.source_path("guide/setup.rst"),
            PathBuf::from("/work/docs/guide/setup.txt")
        );
        assert_eq!(
            ProjectModel::folder(PathBuf::from("/w")).source_path("a/b.rst"),
            PathBuf::from("/w/a/b.rst")
        );
    }

    #[test]
    fn test_source_path_keeps_the_format_of_a_markdown_document() {
        // Given
        let model = sphinx(&[".txt", ".rst"], &[]);

        // When / Then
        assert_eq!(
            model.source_path("guide/setup.md"),
            PathBuf::from("/work/docs/guide/setup.md")
        );
    }

    #[test]
    fn test_in_repository_finds_that_of_another_module() {
        // Given
        let mut model = bazel();
        model.settings.parse.site_module = SiteModule::Unnamed;
        let Membership::Listed(listing) = &mut model.settings.membership else {
            panic!("a listed project");
        };
        let file = PathBuf::from("/cache/external/extdocs+/guide/a.rst");
        listing.insert("_external/extdocs/guide/a.rst".to_string(), file, 0);

        // When / Then
        assert_eq!(
            model.in_repository("_external/extdocs/guide/a.rst"),
            (PathBuf::from("/cache/external/extdocs+"), "guide/a.rst")
        );
        let theirs = PathBuf::from("/cache/external/extdocs+");
        assert_eq!(
            model.modules(),
            BTreeMap::from([("extdocs".to_string(), theirs.clone())])
        );
        for elsewhere in ["guide/a.rst", "_external/a.rst"] {
            assert_eq!(
                model.in_repository(elsewhere),
                (model.source_root.clone(), elsewhere)
            );
        }

        // Given no build, and then the name of the module here
        model.settings.parse.site_module = SiteModule::NoBuild;
        let doc_path = "_external/extdocs/guide/a.rst";
        let own = (model.source_root.clone(), doc_path);
        assert_eq!(model.in_repository(doc_path), own);
        model.settings.parse.site_module = rinx_ast::ModuleName::new("maindocs").ok().into();

        // When / Then
        let own = ("maindocs".to_string(), model.source_root.clone());
        assert_eq!(
            model.modules(),
            BTreeMap::from([own, ("extdocs".to_string(), theirs)])
        );
    }

    #[test]
    fn test_site_config_and_index_settings_carry_the_settings() {
        // Given
        let mut model = ProjectModel::folder(PathBuf::from("/w"));
        model.settings.numfig = true;
        model.settings.numfig_secnum_depth = 2;

        // When
        let config = model.site_config("contents");
        let index = model.index_settings("contents");

        // Then
        assert_eq!(config.root_doc, "contents");
        assert!(config.numfig);
        assert_eq!(config.numfig_secnum_depth, 2);
        assert_eq!(index.root_doc, "contents");
        assert_eq!(index.numfig_secnum_depth, 2);
    }

    /// A Bazel project at `/work` whose library 0 lists `a/index.rst` and
    /// whose library 1, parsed under the `c` domain, lists `b/index.rst`.
    fn bazel() -> ProjectModel {
        let mut listing = Listing::default();
        assert!(listing.insert(
            "a/index.rst".to_string(),
            PathBuf::from("/work/a/index.rst"),
            0
        ));
        assert!(listing.insert(
            "b/index.rst".to_string(),
            PathBuf::from("/work/b/index.rst"),
            1
        ));
        let library = |label: &str, domain| LibraryModel {
            label: label.to_string(),
            deps: Vec::new(),
            documents: BTreeSet::new(),
            parse: ParseSettings {
                domain,
                ..ParseSettings::default()
            },
        };
        ProjectModel {
            source_root: PathBuf::from("/work"),
            source: ProjectSource::Bazel {
                site: "//:site".to_string(),
                manifest: PathBuf::from("/out/site.lsp_manifest.json"),
            },
            settings: ProjectSettings {
                membership: Membership::Listed(listing),
                libraries: vec![
                    library("//a:docs", Domain::Py),
                    library("//b:docs", Domain::C),
                ],
                ..ProjectSettings::default()
            },
        }
    }

    #[test]
    fn test_a_listed_project_has_exactly_its_listed_documents() {
        // Given
        let model = bazel();

        // When / Then
        assert_eq!(
            model.doc_path_of(Path::new("/work/a/index.rst")),
            Some("a/index.rst".to_string())
        );
        assert_eq!(model.doc_path_of(Path::new("/work/a/other.rst")), None);
        assert!(model.lists(Path::new("/work/b/index.rst")));
        assert!(!model.lists(Path::new("/work/b/other.rst")));
        assert!(!model.enters(Path::new("/work/a")));
        assert_eq!(
            model.source_path("b/index.rst"),
            PathBuf::from("/work/b/index.rst")
        );
    }

    #[test]
    fn test_parse_settings_are_the_listing_librarys() {
        // Given
        let model = bazel();

        // When / Then
        assert_eq!(model.parse_settings(Some("b/index.rst")).domain, Domain::C);
        assert_eq!(model.parse_settings(Some("a/index.rst")).domain, Domain::Py);
        assert_eq!(model.parse_settings(None).domain, Domain::Py);
        assert_eq!(
            ProjectModel::folder(PathBuf::from("/w"))
                .parse_settings(Some("b/index.rst"))
                .domain,
            Domain::Py
        );
    }

    #[test]
    fn test_a_listing_refuses_a_second_name_or_file_and_retains_by_name() {
        // Given
        let mut listing = Listing::default();
        assert!(listing.insert("a.rst".to_string(), PathBuf::from("/w/a.rst"), 0));

        // When / Then — neither the name nor the file is listed twice
        assert!(!listing.insert("a.rst".to_string(), PathBuf::from("/w/b.rst"), 0));
        assert!(!listing.insert("b.rst".to_string(), PathBuf::from("/w/a.rst"), 0));
        listing.retain(|doc_path| doc_path != "a.rst");
        assert!(listing.get("a.rst").is_none());
        assert!(!listing.lists(Path::new("/w/a.rst")));
    }

    #[test]
    fn test_site_config_is_the_sites_own_when_the_project_declares_one() {
        // Given
        let mut model = bazel();
        model.settings.site = Some(SiteConfig {
            project: "Docs".to_string(),
            ..SiteConfig::default()
        });

        // When
        let config = model.site_config("contents");

        // Then
        assert_eq!(config.project, "Docs");
        assert_eq!(config.root_doc, "contents");
    }

    #[test]
    fn test_site_config_takes_the_language_of_a_project_declaring_no_site() {
        // Given
        let mut model = bazel();
        model.settings.site = None;
        model.settings.language = SiteLanguage::parse("de").unwrap();

        // When / Then
        assert_eq!(model.site_config("index").language.as_str(), "de");
    }

    #[test]
    fn test_parse_settings_default_to_the_builds() {
        // When
        let settings = ParseSettings::default();

        // Then
        assert_eq!(settings.domain, Domain::Py);
        assert_eq!(settings.default_role, DefaultRole::TITLE_REFERENCE);
        assert_eq!(settings.prolog, None);
        assert_eq!(settings.epilog, None);
    }
}
