//! The `search_symbols` subcommand: writes `search_symbols.js`, the names and
//! titles the site's search matches a query against in the browser.
//!
//! The file's format is a contract with `assets/search.js`, fixed in
//! `docs/decisions/053-search.md` §3. It lists facts only; how they are ranked
//! is the script's.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use anyhow::{Context, Result};
use rinx_ast::{Domain, ObjectType, Registry};
use rinx_entity::EntitySchema;
use rinx_index::{GenIndexEntry, OutlineSection, ProjectIndex, page_path};
use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};

use super::artifact_json::read_artifact;
use super::cli_args::flag_value;
use super::entity_schema::load_entity_schema;
use super::site_targets::{SiteTarget, document_paths, objects, terms};

/// The format's version, which the script checks before reading the rest.
const VERSION: u32 = 1;

pub(super) fn process_search_symbols(index_json: &str, schema: &EntitySchema) -> Result<String> {
    let index: ProjectIndex = read_artifact(index_json, "Project Index")?;
    let json = serde_json::to_string(&build_search_symbols(&index, schema))
        .context("Serialization error")?;
    Ok(format!("rinxSearchSymbols({});\n", script_safe(&json)))
}

pub(crate) fn cmd_search_symbols(args: &[String]) -> Result<()> {
    let index_path = flag_value(args, "--index")?;
    let output = flag_value(args, "--output")?;
    let schema = load_entity_schema(args)?;

    let index_json =
        fs::read_to_string(&index_path).with_context(|| format!("Error reading '{index_path}'"))?;
    let script = process_search_symbols(&index_json, &schema)?;
    fs::write(&output, script).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

/// `json` with what a script could misread escaped: `<`, which could end a
/// `<script>` element or open a comment in one, and the two line separators
/// that end a string literal in JavaScript older than ES2019. All three occur
/// in JSON only inside a string, where an escape means the same.
fn script_safe(json: &str) -> String {
    json.replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// The argument of the file's one call.
#[derive(Debug, Serialize)]
struct SearchSymbols<'a> {
    version: u32,
    /// Each kind of entry: its label, and how its names are matched.
    kinds: Vec<(String, MatchStyle)>,
    /// The page and title of each document a search may lead to. The title of
    /// one with `:no-search:` is empty.
    pages: Vec<(String, String)>,
    entries: Vec<ListedEntry<'a>>,
}

/// How a query is matched against the names of a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum MatchStyle {
    /// By the components of a qualified name.
    Name,
    /// By the words of a title.
    Title,
}

/// What an entry is, in the order the kinds are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EntryKind<'a> {
    Term,
    Object(ObjectType),
    /// An entity, by the name of its type.
    Entity(&'a str),
    Section,
    IndexEntry,
}

impl EntryKind<'_> {
    /// What the reader sees beside a result of this kind.
    fn label(self, schema: &EntitySchema) -> String {
        match self {
            Self::Term => "term".to_string(),
            Self::Object(object_type) => object_label(object_type),
            Self::Entity(type_name) => schema
                .entity_type(type_name)
                .map_or(type_name, |entity_type| entity_type.display_label())
                .to_string(),
            Self::Section => "section".to_string(),
            Self::IndexEntry => "index entry".to_string(),
        }
    }

    const fn style(self) -> MatchStyle {
        match self {
            Self::Object(_) | Self::Entity(_) => MatchStyle::Name,
            Self::Term | Self::Section | Self::IndexEntry => MatchStyle::Title,
        }
    }
}

/// An object type as a reader knows it: a C one names its language, since
/// Python has functions too, and an option is not called by Sphinx's internal
/// `cmdoption`.
fn object_label(object_type: ObjectType) -> String {
    match object_type.domain() {
        Domain::Py => object_type.as_str().to_string(),
        Domain::C => format!("C {}", object_type.as_str()),
        Domain::Std => object_type.role_name().to_string(),
    }
}

/// One thing a reader can search for. The order of the fields is the order
/// entries are listed in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Entry<'a> {
    kind: EntryKind<'a>,
    name: String,
    /// The position of its page in [`SearchSymbols::pages`].
    page: usize,
    anchor: String,
    title: Option<&'a str>,
}

/// An [`Entry`] as the file holds it, its kind a position in
/// [`SearchSymbols::kinds`].
#[derive(Debug)]
struct ListedEntry<'a> {
    kind: usize,
    entry: Entry<'a>,
}

impl Serialize for ListedEntry<'_> {
    /// `[name, kind, page, anchor]`, with the title as a fifth element where
    /// there is one.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Entry {
            name,
            page,
            anchor,
            title,
            ..
        } = &self.entry;
        let mut list = serializer.serialize_seq(Some(4 + usize::from(title.is_some())))?;
        list.serialize_element(name)?;
        list.serialize_element(&self.kind)?;
        list.serialize_element(page)?;
        list.serialize_element(anchor)?;
        if let Some(title) = title {
            list.serialize_element(title)?;
        }
        list.end()
    }
}

/// Everything the site's search knows by name, sorted and without repeats.
fn build_search_symbols<'a>(index: &'a ProjectIndex, schema: &EntitySchema) -> SearchSymbols<'a> {
    let pages = SitePages::of(index);
    let mut collector = Collector {
        pages: &pages,
        entries: BTreeSet::new(),
    };
    collector.add_terms(index);
    collector.add_objects(index);
    collector.add_entities(index);
    collector.add_sections(index);
    // Last, as it leaves out what the others already list.
    collector.add_index_entries(index);
    let mut entries: Vec<Entry<'_>> = collector.entries.into_iter().collect();
    let pages = keep_found_pages(pages, &mut entries);

    let kinds: BTreeSet<EntryKind<'_>> = entries.iter().map(|entry| entry.kind).collect();
    let positions: BTreeMap<EntryKind<'_>, usize> = kinds
        .iter()
        .enumerate()
        .map(|(position, kind)| (*kind, position))
        .collect();
    SearchSymbols {
        version: VERSION,
        kinds: kinds
            .iter()
            .map(|kind| (kind.label(schema), kind.style()))
            .collect(),
        entries: entries
            .into_iter()
            .map(|entry| ListedEntry {
                kind: positions[&entry.kind],
                entry,
            })
            .collect(),
        pages,
    }
}

/// The page of each document and its title, without those a search cannot lead
/// to: a page left out of the search that has none of `entries`. Each entry is
/// given its page's position among the rest.
fn keep_found_pages(pages: SitePages<'_>, entries: &mut [Entry<'_>]) -> Vec<(String, String)> {
    let with_entries: BTreeSet<usize> = entries.iter().map(|entry| entry.page).collect();
    let mut kept = Vec::new();
    let mut positions = BTreeMap::new();
    for (page, listed) in pages.listed.into_iter().enumerate() {
        if with_entries.contains(&page) || !pages.left_out.contains(&page) {
            positions.insert(page, kept.len());
            kept.push(listed);
        }
    }
    for entry in entries {
        entry.page = positions[&entry.page];
    }
    kept
}

/// The site's pages, and which of them each document is.
struct SitePages<'a> {
    /// Each page's path and title, sorted by path.
    listed: Vec<(String, String)>,
    /// Each document's position in `listed`.
    positions: BTreeMap<&'a str, usize>,
    /// The positions of the documents with `:no-search:`.
    left_out: BTreeSet<usize>,
}

impl<'a> SitePages<'a> {
    fn of(index: &'a ProjectIndex) -> Self {
        let mut documents: Vec<(String, &str)> = document_paths(index)
            .into_iter()
            .map(|doc_path| (page_path(doc_path), doc_path))
            .collect();
        documents.sort_unstable();
        let positions = documents
            .iter()
            .enumerate()
            .map(|(position, (_, doc_path))| (*doc_path, position))
            .collect();
        let left_out = documents
            .iter()
            .enumerate()
            .filter(|(_, (_, doc_path))| index.no_search_documents.contains(*doc_path))
            .map(|(position, _)| position)
            .collect();
        let listed = documents
            .into_iter()
            .map(|(path, doc_path)| {
                let title = if index.no_search_documents.contains(doc_path) {
                    String::new()
                } else {
                    page_title(index.document_title(doc_path), &path)
                };
                (path, title)
            })
            .collect();
        Self {
            listed,
            positions,
            left_out,
        }
    }
}

/// What the page at `path` is listed as: its document's `title`, or its path
/// without the extension where the document has none.
fn page_title(title: Option<&str>, path: &str) -> String {
    title
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| path.strip_suffix(".html").unwrap_or(path))
        .to_string()
}

/// Gathers the entries of a site.
struct Collector<'p, 'a> {
    pages: &'p SitePages<'a>,
    entries: BTreeSet<Entry<'a>>,
}

impl<'a> Collector<'_, 'a> {
    /// Adds `target` as a `kind`, unless it has no name to search for or no
    /// anchor to link to, or its document has `:no-search:`. Of such a one a
    /// search finds the objects, as Sphinx's does, and the entities, which are
    /// objects of rinx's own.
    fn add(&mut self, kind: EntryKind<'a>, target: &SiteTarget<'_>, title: Option<&'a str>) {
        let Some(page) = self.pages.positions.get(target.doc_path) else {
            return;
        };
        let is_object = matches!(kind, EntryKind::Object(_) | EntryKind::Entity(_));
        if self.pages.left_out.contains(page) && !is_object {
            return;
        }
        if target.name.is_empty() || target.anchor.is_empty() {
            return;
        }
        self.entries.insert(Entry {
            kind,
            name: target.name.to_string(),
            page: *page,
            anchor: target.anchor.to_string(),
            title,
        });
    }

    /// Adds every glossary term, one that several definitions claim included:
    /// a reference to it is ambiguous, but a reader searching for it wants to
    /// see each place.
    fn add_terms(&mut self, index: &ProjectIndex) {
        for (namespace, _) in index.names_by_namespace() {
            for (_, term) in terms(index, namespace) {
                self.add(EntryKind::Term, &term, None);
            }
        }
        for (term, claimants) in index
            .names_by_namespace()
            .flat_map(|(_, names)| &names.ambiguous_definitions.glossary_terms)
        {
            for (doc_path, anchor) in claimants {
                let term = SiteTarget {
                    name: term.as_str(),
                    doc_path,
                    anchor: anchor.as_str().into(),
                };
                self.add(EntryKind::Term, &term, None);
            }
        }
    }

    /// Adds every object, contested ones included as [`Self::add_terms`] does.
    fn add_objects(&mut self, index: &ProjectIndex) {
        for (namespace, _) in index.names_by_namespace() {
            for (object_type, object) in objects(index, namespace) {
                self.add(EntryKind::Object(object_type), &object, None);
            }
        }
        for (name, types) in index
            .names_by_namespace()
            .flat_map(|(_, names)| &names.ambiguous_definitions.domain_objects)
        {
            for (object_type, claimants) in types {
                for doc_path in claimants {
                    let object = SiteTarget::object(*object_type, name.as_str(), doc_path);
                    self.add(EntryKind::Object(*object_type), &object, None);
                }
            }
        }
    }

    /// Adds every entity at the anchor its definition renders with — not the
    /// one recorded for its target, which is kept under a lowercased name and
    /// so may be that of a label differing only in case.
    fn add_entities(&mut self, index: &'a ProjectIndex) {
        for (id, record) in &index.entities {
            let entity = SiteTarget {
                name: id.as_str(),
                doc_path: &record.doc_path,
                anchor: rinx_ast::entity_anchor(id.as_str()).into(),
            };
            let title = record.title.as_deref().filter(|title| !title.is_empty());
            self.add(EntryKind::Entity(&record.type_name), &entity, title);
        }
    }

    /// Adds every heading but those that are their page's title, whose
    /// sections are added all the same.
    fn add_sections(&mut self, index: &ProjectIndex) {
        for (doc_path, outline) in &index.document_outlines {
            for section in &outline.sections {
                if outline.title_section.as_ref() == Some(&section.id) {
                    self.add_section_list(doc_path, &section.children);
                } else {
                    self.add_section_list(doc_path, std::slice::from_ref(section));
                }
            }
            self.add_section_list(doc_path, &outline.object_sections);
        }
    }

    fn add_section_list(&mut self, doc_path: &str, sections: &[OutlineSection]) {
        for section in sections {
            let target = SiteTarget {
                name: &section.title,
                doc_path,
                anchor: section.id.as_str().into(),
            };
            self.add(EntryKind::Section, &target, None);
            self.add_section_list(doc_path, &section.children);
        }
    }

    /// Adds the general index's entries that lead somewhere no other entry
    /// does: not those an object or a term made, those saying no more than a
    /// title of the same page, or a registry role's.
    fn add_index_entries(&mut self, index: &ProjectIndex) {
        let mut covered_anchors: BTreeSet<(usize, String)> = BTreeSet::new();
        let mut covered_texts: BTreeSet<(usize, String)> = self
            .pages
            .listed
            .iter()
            .enumerate()
            .map(|(page, (_, title))| (page, title.to_lowercase()))
            .collect();
        for entry in &self.entries {
            if matches!(entry.kind, EntryKind::Term | EntryKind::Object(_)) {
                covered_anchors.insert((entry.page, entry.anchor.clone()));
            }
            if matches!(entry.kind, EntryKind::Term | EntryKind::Section) {
                covered_texts.insert((entry.page, entry.name.to_lowercase()));
            }
        }
        for entry in &index.genindex_entries {
            let Some(page) = self.pages.positions.get(entry.doc_path.as_str()) else {
                continue;
            };
            let text = index_entry_text(entry);
            if is_citation(entry)
                || covered_anchors.contains(&(*page, entry.anchor.clone()))
                || covered_texts.contains(&(*page, text.to_lowercase()))
            {
                continue;
            }
            let target = SiteTarget {
                name: &text,
                doc_path: &entry.doc_path,
                anchor: entry.anchor.as_str().into(),
            };
            self.add(EntryKind::IndexEntry, &target, None);
        }
    }
}

/// An index entry as one line: `primary`, or `primary; subentry`.
fn index_entry_text(entry: &GenIndexEntry) -> String {
    match &entry.subentry {
        Some(subentry) => format!("{}; {subentry}", entry.primary),
        None => entry.primary.clone(),
    }
}

/// Whether `entry` is in the form a registry role (`:pep:`, `:rfc:`) files
/// its mention: below the registry's group. It says where a document is
/// cited, not where it is explained.
fn is_citation(entry: &GenIndexEntry) -> bool {
    entry.subentry.is_some()
        && Registry::ALL
            .iter()
            .any(|registry| registry.index_group() == entry.primary)
}

#[cfg(test)]
mod tests;
