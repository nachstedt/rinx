//! Resolving a link that Markdown writes to something of the project or of an
//! inventory.
//!
//! What its destination means was decided while parsing, but whether there is
//! such a thing is known only here. The order in which places are searched is
//! MyST-Parser's (`docs/decisions/054-myst-markdown.md`, section 9): what the
//! page itself has comes first, then all that `:any:` finds.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rinx_ast::{
    FragmentedPath, InventoryFilter, InventoryMatcher, InventoryName, InventorySelector,
    MarkdownTarget, Namespace, ObjectName, RefusedPath, SourceFormat, TargetName, TermName,
    resolve_from_document,
};
use rinx_index::{DefinedNames, LABEL_TYPE, NamesView, ProjectIndex, TERM_TYPE};

use super::search::{FullName, unless_in_another_namespace, without_prefix};
use super::{
    AnyHit, AnyResolution, AnyResolver, ExternalHit, InventoryEntryTypes, LinkPlace, LinkPlaces,
    unless_path_fault, unless_unprefixed,
};
use crate::broken_link::{BrokenLinkKind, PathConstruct};

/// How many listings with different addresses a message names.
const NAMED_LISTINGS: usize = 3;

/// What a Markdown link leads to.
#[derive(Debug)]
pub(crate) enum LinkedThing<'a> {
    /// A document, as a whole.
    Document(&'a str),
    /// A heading or a label.
    Place(LinkPlace),
    /// A file the site serves for download, by its path from the source root.
    /// One above that root starts with `..`, which only an editor finds.
    File(PathBuf),
    /// What `:any:` finds, or a label of the page, and the prefix that led there.
    Named(AnyHit<'a>, Option<&'a str>),
    /// What an inventory lists.
    External(ExternalHit<'a>),
}

/// Resolves the Markdown links of one document.
pub(crate) struct MarkdownLinkResolver<'r, 'a> {
    pub any: AnyResolver<'r, 'a>,
    pub places: &'r LinkPlaces<'a>,
    /// The document the links are written in, by its path, or by its name when it
    /// is the page being rendered.
    pub written_in: &'r str,
}

impl<'a> MarkdownLinkResolver<'_, 'a> {
    /// What `target` leads to, or why it leads nowhere.
    pub(crate) fn resolve(
        &self,
        target: &MarkdownTarget,
    ) -> Result<LinkedThing<'a>, BrokenLinkKind> {
        match target {
            MarkdownTarget::Name(name) => self.name(name),
            MarkdownTarget::Document(path) => self.document(path).unwrap_or_else(|| {
                Err(match self.source_path(&path.path) {
                    Err(refused) if refused.is_above_source_root() => {
                        BrokenLinkKind::LinkAboveSourceRoot
                    }
                    _ => self.missed_path(BrokenLinkKind::LinkToDocument, &path.path),
                })
            }),
            MarkdownTarget::Path(path) => self.path(path),
            // The build refused one above the source root while parsing.
            MarkdownTarget::File(path) => Ok(LinkedThing::File(
                self.source_path(path)
                    .unwrap_or_else(RefusedPath::into_path),
            )),
            MarkdownTarget::Inventory(filter) => self.listing(filter),
        }
    }

    const fn index(&self) -> &'a ProjectIndex {
        self.any.names.index()
    }

    /// The path from the source root that `written` stands for.
    fn source_path(&self, written: &str) -> Result<PathBuf, RefusedPath> {
        resolve_from_document(written, self.index().written_in(self.written_in))
    }

    /// Why `written` leads nowhere: `missed`, unless its path is to blame.
    fn missed_path(&self, missed: BrokenLinkKind, written: &str) -> BrokenLinkKind {
        let construct = PathConstruct::Link;
        unless_path_fault(missed, construct, self.index(), self.written_in, written)
    }

    /// `#name`: a label or slug of this page, what `:any:` finds, or an id of
    /// this page.
    fn name(&self, name: &str) -> Result<LinkedThing<'a>, BrokenLinkKind> {
        let page = self.places.indexed_path(self.written_in);
        if let Some(found) = self
            .label(page, name)
            .or_else(|| self.places.slug(page, name).map(LinkedThing::Place))
        {
            return Ok(found);
        }
        match self.anything(name) {
            Err(BrokenLinkKind::Link) => self
                .places
                .id(page, name)
                .map(LinkedThing::Place)
                .ok_or_else(|| self.unless_unprefixed(BrokenLinkKind::Link, name)),
            found => found,
        }
    }

    /// What the label `name` of the document at `doc_path` is shown as: the
    /// `:name:` of an equation by its number, as `:any:` does.
    fn label(&self, doc_path: &str, name: &str) -> Option<LinkedThing<'a>> {
        let name = TargetName::new(name);
        if let Some(contested) = self.places.contested_label(doc_path, &name) {
            return Some(LinkedThing::Place(contested));
        }
        // In the namespace of that document, which may be another one than that
        // of the page.
        let label = self.index().names_seen_in(doc_path).own_label(&name)?;
        (label.doc_path() == doc_path).then(|| LinkedThing::Named(AnyHit::of_label(label), None))
    }

    /// The label that `target` reached `place` by, when that was its id: what a
    /// renamed label takes along.
    pub(crate) fn label_reached(
        &self,
        target: &MarkdownTarget,
        place: &LinkPlace,
    ) -> Option<AnyHit<'a>> {
        let written = match target {
            MarkdownTarget::Name(name) => name,
            MarkdownTarget::Document(path) | MarkdownTarget::Path(path) => {
                path.fragment.as_ref()?
            }
            MarkdownTarget::File(_) | MarkdownTarget::Inventory(_) => return None,
        };
        if *written != place.id || self.places.slug(&place.doc_path, written).is_some() {
            return None;
        }
        let label = self.places.label_with_id(&place.doc_path, written)?;
        Some(AnyHit::Label(label))
    }

    /// The document that `path` names and the place in it, if there is such a
    /// document. `page.md#` is the document itself, as in MyST-Parser.
    fn document(&self, path: &FragmentedPath) -> Option<Result<LinkedThing<'a>, BrokenLinkKind>> {
        let named = self.source_path(&path.path).ok()?;
        let document = self.index().find_document(&named.to_string_lossy())?;
        let Some(fragment) = path.fragment.as_deref().filter(|it| !it.is_empty()) else {
            return Some(Ok(LinkedThing::Document(document)));
        };
        let place = self
            .places
            .slug(document, fragment)
            .or_else(|| self.places.id(document, fragment))
            .map(LinkedThing::Place)
            .or_else(|| self.label(document, fragment));
        Some(place.ok_or_else(|| self.missed_place(document, fragment)))
    }

    /// Why the document at `doc_path` has no place `name`: nothing there has the
    /// name, or it is a label defined more than once, which the index gives to
    /// none.
    fn missed_place(&self, doc_path: &str, name: &str) -> BrokenLinkKind {
        let claimants = self
            .index()
            .names_seen_in(doc_path)
            .own_contested_label(&TargetName::new(name))
            .filter(|claimants| claimants.contains(doc_path));
        match claimants {
            Some(claimants) => BrokenLinkKind::AmbiguousTarget {
                documents: claimants.iter().cloned().collect(),
            },
            None => BrokenLinkKind::LinkIntoDocument {
                document: doc_path.to_string(),
            },
        }
    }

    /// `path#name`: a document, else a file, for which a fragment means
    /// nothing, else what `:any:` finds for the whole.
    fn path(&self, path: &FragmentedPath) -> Result<LinkedThing<'a>, BrokenLinkKind> {
        if let Some(found) = self.document(path) {
            return found;
        }
        let (file, missed) = match self.source_path(&path.path) {
            Ok(file) => (
                file,
                self.missed_path(BrokenLinkKind::LinkToPath, &path.path),
            ),
            Err(refused) if refused.is_above_source_root() => {
                (refused.into_path(), BrokenLinkKind::LinkAboveSourceRoot)
            }
            Err(_) => return Err(self.missed_path(BrokenLinkKind::LinkToPath, &path.path)),
        };
        if self.serves(&file) {
            return Ok(LinkedThing::File(file));
        }
        // `:any:` finds a document by a name that climbs too far, as Sphinx's
        // does, but there the name has no suffix, and with one is a file's.
        if missed == BrokenLinkKind::LinkAboveSourceRoot
            && SourceFormat::of_path(&path.path).is_some()
        {
            return Err(missed);
        }
        let name = path.to_string();
        match self.anything(&name) {
            Err(BrokenLinkKind::Link) => Err(self.unless_unprefixed(missed, &name)),
            found => found,
        }
    }

    /// Whether the site serves `file` for download.
    fn serves(&self, file: &Path) -> bool {
        self.index()
            .linked_files
            .contains(file.to_string_lossy().as_ref())
    }

    /// What `:any:` finds for `name`, or nearly: see [`AnyResolver::resolve_link`].
    fn anything(&self, name: &str) -> Result<LinkedThing<'a>, BrokenLinkKind> {
        match self.any.resolve_link(self.written_in, name) {
            AnyResolution::Local { mut hits, prefix } if hits.len() == 1 => hits
                .pop()
                .map(|hit| LinkedThing::Named(hit, prefix))
                .ok_or(BrokenLinkKind::Link),
            AnyResolution::Local { hits, prefix } => {
                let name = without_prefix(name, name, prefix);
                let format = SourceFormat::Markdown;
                let hits = hits.iter();
                let roles = hits.map(|hit| hit.disambiguating_role(name, self.any.names, format));
                Err(BrokenLinkKind::AmbiguousLink {
                    candidates: roles.collect(),
                })
            }
            AnyResolution::Contested(documents) => {
                Err(BrokenLinkKind::AmbiguousTarget { documents })
            }
            AnyResolution::External(hit) => Ok(LinkedThing::External(hit)),
            AnyResolution::NotFound => Err(BrokenLinkKind::Link),
        }
    }

    /// `missed`, what a link to `name` is that leads nowhere, or that another
    /// namespace or an inventory has the name under a type that needs a prefix. A
    /// link reaches what an inventory lists with `inv:`, since a prefix in a path
    /// would be one of an address.
    fn unless_unprefixed(&self, missed: BrokenLinkKind, name: &str) -> BrokenLinkKind {
        let missed = unless_in_another_namespace(
            self.any.names,
            &InventorySelector::Any,
            missed,
            |step| (self.any).full_names_of_link(step, self.written_in, name),
            way_by_link,
        );
        let missed = match missed {
            Ok(unprefixed) => return unprefixed,
            Err(missed) => missed,
        };
        let every = InventoryEntryTypes::Every;
        unless_unprefixed(self.index(), &every, name, missed, |hit, entry_type| {
            let inventory = hit.inventory.name.as_str();
            let listing = InventoryFilter::for_listing(inventory, entry_type, &hit.target.name);
            format!("write '{}'", listing.destination())
        })
    }

    /// `inv:…#name`: what `filter` matches, when all of it has one address. A
    /// namespace is an inventory of its names here, as in `:external+name:`.
    fn listing(&self, filter: &InventoryFilter) -> Result<LinkedThing<'a>, BrokenLinkKind> {
        let matcher = filter.matcher();
        let mut first = None;
        let mut addresses = BTreeSet::new();
        let mut candidates = Vec::new();
        let definitions = self.definitions_matching(&matcher).into_iter();
        let definitions = definitions.map(|(namespace, hit)| {
            let name = hit.full_name(&hit.listed_name());
            let written = match namespace.name() {
                Some(prefix) => listing_of(prefix, &name),
                None => name
                    .external_role(SourceFormat::Markdown)
                    .unwrap_or_else(|| name.written.clone()),
            };
            (hit.address(), written, LinkedThing::Named(hit, None))
        });
        let inventories = self.index().external_inventories.iter();
        let listings = inventories.flat_map(|inventory| {
            let name = inventory.name.as_str();
            inventory
                .matches(&matcher)
                .map(move |(entry_type, target)| {
                    let hit = ExternalHit::new(inventory, target);
                    let listing =
                        InventoryFilter::for_listing(name, entry_type.as_str(), &target.name);
                    let written = listing.destination();
                    (hit.href(""), written, LinkedThing::External(hit))
                })
        });
        for (address, written, found) in definitions.chain(listings) {
            if !addresses.insert(address) {
                continue;
            }
            if candidates.len() == NAMED_LISTINGS {
                candidates.push("...".to_string());
                return Err(BrokenLinkKind::AmbiguousInventoryLink { candidates });
            }
            candidates.push(written);
            first.get_or_insert(found);
        }
        match first {
            Some(found) if candidates.len() == 1 => Ok(found),
            Some(_) => Err(BrokenLinkKind::AmbiguousInventoryLink { candidates }),
            None => Err(self.unlisted(matcher.literal_inventory())),
        }
    }

    /// What `matcher` means of the site's own names, each with its namespace. That
    /// of the page is among those searched only if it is named.
    fn definitions_matching(&self, matcher: &InventoryMatcher) -> Vec<(&'a Namespace, AnyHit<'a>)> {
        let index = self.index();
        let is_searched = |namespace: &Namespace| {
            let name = namespace.name().unwrap_or_default();
            let is_named = matcher.literal_inventory() == Some(name);
            matcher.matches_inventory(name) && (is_named || !self.any.names.is_of(namespace))
        };
        let namespaces = index.names_by_namespace();
        let searched = namespaces.filter(|(namespace, _)| is_searched(namespace));
        let found = searched.flat_map(|(namespace, names)| {
            let labels = labels_matching(index.names_seen_from(namespace), matcher);
            let hits = labels.into_iter().chain(terms_matching(names, matcher));
            let hits = hits.chain(objects_matching(names, matcher));
            hits.map(move |hit| (namespace, hit))
        });
        found.collect()
    }

    /// Why no inventory lists what a link asks for, which names the inventory
    /// `named`: the site may have none of that name.
    fn unlisted(&self, named: Option<&str>) -> BrokenLinkKind {
        let undeclared = named
            .and_then(|name| InventoryName::new(name).ok())
            .filter(|name| {
                let inventories = &self.index().external_inventories;
                !self.index().has_namespace(name.as_str())
                    && inventories.iter().all(|inventory| inventory.name != *name)
            });
        undeclared.map_or(
            BrokenLinkKind::InventoryLink,
            BrokenLinkKind::UnknownInventory,
        )
    }
}

/// The labels of the namespace of `names` that `matcher` means.
fn labels_matching<'a>(names: NamesView<'a>, matcher: &InventoryMatcher) -> Vec<AnyHit<'a>> {
    if !matcher.matches_type(LABEL_TYPE) {
        return Vec::new();
    }
    if let Some(name) = matcher.literal_name() {
        let label = names.own_label(&TargetName::new(name));
        return label.map(AnyHit::of_label).into_iter().collect();
    }
    let labels = names.own_labels();
    let labels = labels.filter(|label| matcher.matches_name(label.name().as_str()));
    labels.map(AnyHit::of_label).collect()
}

/// The glossary terms of `names` that `matcher` means.
fn terms_matching<'a>(names: &'a DefinedNames, matcher: &InventoryMatcher) -> Vec<AnyHit<'a>> {
    if !matcher.matches_type(TERM_TYPE) {
        return Vec::new();
    }
    let terms = &names.glossary_terms;
    let found: Vec<_> = if let Some(name) = matcher.literal_name() {
        let term = terms.get_key_value(&TermName::new(name));
        term.into_iter().collect()
    } else {
        let terms = terms.iter();
        terms
            .filter(|(name, _)| matcher.matches_name(name.as_str()))
            .collect()
    };
    let hits = found.into_iter();
    hits.map(|(name, location)| AnyHit::Term { name, location })
        .collect()
}

/// The domain objects of `names`, options among them, that `matcher` means.
fn objects_matching<'a>(names: &'a DefinedNames, matcher: &InventoryMatcher) -> Vec<AnyHit<'a>> {
    let objects = &names.domain_objects;
    let found: Vec<_> = if let Some(name) = matcher.literal_name() {
        let object = objects.get_key_value(&ObjectName::new(name));
        object.into_iter().collect()
    } else {
        let objects = objects.iter();
        objects
            .filter(|(name, _)| matcher.matches_name(name.as_str()))
            .collect()
    };
    let typed = found.into_iter().flat_map(|(name, types)| {
        let types = types.iter();
        types.map(move |(object_type, doc_path)| (name, *object_type, doc_path))
    });
    let typed = typed
        .filter(|(_, object_type, _)| matcher.matches_type(&object_type.domain_qualified_str()));
    typed
        .map(|(name, object_type, doc_path)| AnyHit::of_object(object_type, name, doc_path))
        .collect()
}

/// What to write for a link to lead to `found`, all that its search finds in the
/// namespace called `prefix`: a role where that has no name, for which there is no
/// link.
fn way_by_link(prefix: Option<&str>, found: &[FullName]) -> Option<String> {
    let ways: Option<Vec<String>> = match (prefix, found) {
        (Some(prefix), [one]) => Some(vec![destination_of(prefix, one)]),
        (Some(prefix), several) => Some(several.iter().map(|it| listing_of(prefix, it)).collect()),
        (None, several) => {
            let roles = several.iter();
            let roles = roles.map(|it| it.external_role(SourceFormat::Markdown));
            roles.collect()
        }
    };
    Some(format!("write '{}'", ways?.join("' or '")))
}

/// The link to `name` in the namespace called `prefix`, as it is written in a
/// Markdown file.
fn destination_of(prefix: &str, name: &FullName) -> String {
    let is_plain = |character: char| character.is_alphanumeric() || "-_.:".contains(character);
    if name.written.chars().all(is_plain) && prefix.chars().all(is_plain) {
        format!("#{prefix}:{}", name.written)
    } else {
        listing_of(prefix, name)
    }
}

/// As [`destination_of`], by an `inv:` link, which can hold any name, or by a role
/// for what no inventory lists.
fn listing_of(prefix: &str, name: &FullName) -> String {
    match &name.entry_type {
        Some(entry_type) => {
            InventoryFilter::for_listing(prefix, entry_type, &name.listed).destination()
        }
        None => name.prefixed_role(prefix, SourceFormat::Markdown),
    }
}

#[cfg(test)]
mod tests {
    use crate::test_support::{labels_in, names_mut};
    use std::collections::BTreeMap;

    use rinx_ast::{ObjectType, PyObjectType};
    use rinx_index::{ExternalInventory, LinkedHeading};
    use rinx_inventory::{Inventory, InventoryEntry};

    use super::*;
    use crate::resolution::DomainObjectResolver;

    /// What a link to `target` in `sub/a.md` leads to, shortened.
    fn resolved(index: &ProjectIndex, target: &MarkdownTarget) -> Result<String, BrokenLinkKind> {
        let names = index.names_seen_in("sub/a.md");
        let resolver = MarkdownLinkResolver {
            any: AnyResolver {
                names,
                domains: &DomainObjectResolver::new(names),
            },
            places: &LinkPlaces::new(names, None),
            written_in: "sub/a.md",
        };
        resolver.resolve(target).map(|found| match found {
            LinkedThing::Document(path) => format!("document {path}"),
            LinkedThing::Place(place) => format!("place {}#{}", place.doc_path, place.id),
            LinkedThing::File(path) => format!("file {}", path.display()),
            LinkedThing::Named(AnyHit::Label(label), _) => {
                format!("label {}#{}", label.doc_path(), label.name().as_str())
            }
            LinkedThing::Named(AnyHit::Document { doc_path }, _) => format!("any {doc_path}"),
            LinkedThing::Named(..) => "object".to_string(),
            LinkedThing::External(hit) => format!("external {}", hit.href("")),
        })
    }

    fn name(name: &str) -> MarkdownTarget {
        MarkdownTarget::Name(name.to_string())
    }

    fn path(path: &str) -> MarkdownTarget {
        MarkdownTarget::Path(FragmentedPath::new(path))
    }

    #[test]
    fn test_a_path_in_another_module_is_followed_for_pages_and_files() {
        // Given
        let mut index = ProjectIndex::default();
        let page = "_external/extdocs/a.md";
        index.documents.insert(page.to_string());
        index
            .linked_files
            .insert("_external/extdocs/a.csv".to_string());
        let file = MarkdownTarget::File("extdocs:/a.csv".to_string());
        let code = |target: &MarkdownTarget| resolved(&index, target).unwrap_err();

        // When / Then
        let found = resolved(&index, &path("extdocs:/a.md"));
        assert_eq!(found, Ok(format!("document {page}")));
        let found_file = Ok("file _external/extdocs/a.csv".to_string());
        assert_eq!(resolved(&index, &path("extdocs:/a.csv")), found_file);
        assert_eq!(resolved(&index, &file), found_file);
        assert_eq!(code(&path("extdocs:/b.md")), BrokenLinkKind::LinkToPath);
        for wrong in ["typo:/a.md", "/external/extdocs+/a.md"] {
            let document = MarkdownTarget::Document(FragmentedPath::new(wrong));
            for target in [path(wrong), document] {
                let kind = code(&target);
                assert!(matches!(kind, BrokenLinkKind::WrongPath { .. }), "{kind:?}");
            }
        }
    }

    /// Documents in either format, with a label, a slug and a title that has
    /// one name among them.
    fn index() -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for document in ["sub/a.md", "sub/b.md", "c.rst"] {
            index.documents.insert(document.to_string());
            index.title_headings.insert(
                document.to_string(),
                LinkedHeading {
                    id: "title".to_string(),
                    title: "Title".to_string(),
                },
            );
        }
        for (label, document) in [("here", "sub/a.md"), ("there", "c.rst")] {
            names_mut(&mut index)
                .targets
                .insert(TargetName::new(label), document.to_string());
        }
        for document in ["sub/a.md", "sub/b.md"] {
            let heading = |id: &str| LinkedHeading {
                id: id.to_string(),
                title: "Slugged".to_string(),
            };
            index.heading_slugs.insert(
                document.to_string(),
                BTreeMap::from([
                    ("here".to_string(), heading("slug-of-here")),
                    ("there".to_string(), heading("slug-of-there")),
                ]),
            );
        }
        index
    }

    #[test]
    fn test_a_name_is_a_label_then_a_slug_then_anything_then_an_id_of_the_page() {
        // Given
        let mut index = index();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "f",
            "c.rst",
        );

        // When / Then
        for (written, expected) in [
            ("here", "label sub/a.md#here"),
            ("there", "place sub/a.md#slug-of-there"),
            ("f", "object"),
            ("b", "any sub/b.md"),
            ("title", "place sub/a.md#title"),
        ] {
            assert_eq!(resolved(&index, &name(written)), Ok(expected.to_string()));
        }
        assert_eq!(resolved(&index, &name("no")), Err(BrokenLinkKind::Link));
        assert_eq!(resolved(&index, &name("")), Err(BrokenLinkKind::Link));
    }

    #[test]
    fn test_a_document_needs_its_suffix_and_a_fragment_that_it_has() {
        // Given
        let index = index();
        let document = |path| MarkdownTarget::Document(FragmentedPath::new(path));

        // When / Then
        for (written, expected) in [
            ("b.md", "document sub/b.md"),
            ("/c.rst", "document c.rst"),
            ("../c.rst#title", "place c.rst#title"),
            ("../c.rst#there", "place c.rst#there"),
            ("b.md#there", "place sub/b.md#slug-of-there"),
            ("b.md#", "document sub/b.md"),
        ] {
            assert_eq!(
                resolved(&index, &document(written)),
                Ok(expected.to_string())
            );
        }
        assert_eq!(
            resolved(&index, &document("b")),
            Err(BrokenLinkKind::LinkToDocument)
        );
        assert_eq!(
            resolved(&index, &document("b.md#no")),
            Err(BrokenLinkKind::LinkIntoDocument {
                document: "sub/b.md".to_string()
            })
        );
    }

    #[test]
    fn test_a_label_defined_twice_is_said_to_be_so_in_a_document_that_has_it() {
        // Given
        let mut index = index();
        let documents: Vec<String> = ["c.rst", "sub/a.md"].map(str::to_string).into();
        names_mut(&mut index)
            .ambiguous_definitions
            .targets
            .insert(TargetName::new("dup"), documents.iter().cloned().collect());

        // When / Then
        assert_eq!(
            resolved(&index, &path("../c.rst#Dup")),
            Err(BrokenLinkKind::AmbiguousTarget { documents })
        );
        assert_eq!(
            resolved(&index, &path("b.md#dup")),
            Err(BrokenLinkKind::LinkIntoDocument {
                document: "sub/b.md".to_string()
            })
        );
    }

    #[test]
    fn test_a_path_is_a_document_then_a_served_file_then_anything() {
        // Given
        let mut index = index();
        for file in ["sub/x.txt", "there"] {
            index.linked_files.insert(file.to_string());
        }

        // When / Then
        for (written, expected) in [
            ("b.md", "document sub/b.md"),
            ("b", "any sub/b.md"),
            ("x.txt", "file sub/x.txt"),
            ("x.txt#L3", "file sub/x.txt"),
            ("/there", "file there"),
            ("there", "label c.rst#there"),
        ] {
            assert_eq!(resolved(&index, &path(written)), Ok(expected.to_string()));
        }
        assert_eq!(
            resolved(&index, &path("y.txt")),
            Err(BrokenLinkKind::LinkToPath)
        );
        assert_eq!(
            resolved(&index, &path("b.md#no")),
            Err(BrokenLinkKind::LinkIntoDocument {
                document: "sub/b.md".to_string()
            })
        );
    }

    #[test]
    fn test_a_path_above_the_source_root_is_neither_a_document_nor_a_name_below_it() {
        // Given — each has a namesake below the root, where the climb would end
        let mut index = index();
        index.linked_files.insert("x.txt".to_string());
        let document = |path| MarkdownTarget::Document(FragmentedPath::new(path));

        // When / Then
        for target in [
            path("../../c.rst"),
            path("../../c.rst#title"),
            path("/../c.rst"),
            path("../../x.txt"),
            document("../../c.rst"),
        ] {
            assert_eq!(
                resolved(&index, &target),
                Err(BrokenLinkKind::LinkAboveSourceRoot),
                "{target}"
            );
        }

        // When / Then — the name of a document stops there, as Sphinx's does
        assert_eq!(
            resolved(&index, &path("../../c")),
            Ok("any c.rst".to_string())
        );

        // When an editor finds the file there
        index.linked_files.insert("../x.txt".to_string());

        // Then
        assert_eq!(
            resolved(&index, &path("../../x.txt")),
            Ok("file ../x.txt".to_string())
        );
    }

    #[test]
    fn test_a_file_is_linked_whether_or_not_it_is_declared() {
        // Given
        let file = MarkdownTarget::File("../x.txt".to_string());

        // When / Then
        assert_eq!(resolved(&index(), &file), Ok("file x.txt".to_string()));
    }

    #[test]
    fn test_a_name_of_several_things_leads_to_none() {
        // Given
        let mut index = index();
        for object_type in [PyObjectType::Function, PyObjectType::Class] {
            names_mut(&mut index).insert_domain_object(ObjectType::Py(object_type), "f", "c.rst");
        }
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("dup"),
            ["c.rst", "sub/b.md"].map(str::to_string).into(),
        );

        // When / Then — as the page writes them, which is Markdown
        assert_eq!(
            resolved(&index, &name("f")),
            Err(BrokenLinkKind::AmbiguousLink {
                candidates: ["{py:func}`f`", "{py:class}`f`"].map(str::to_string).into()
            })
        );
        assert_eq!(
            resolved(&index, &name("dup")),
            Err(BrokenLinkKind::AmbiguousTarget {
                documents: ["c.rst", "sub/b.md"].map(str::to_string).into()
            })
        );
    }

    /// An inventory `name` listing `entries`: a type, a name and an address.
    fn inventory(name: &str, entries: &[(&str, &str, &str)]) -> ExternalInventory {
        let entries = entries
            .iter()
            .map(|(entry_type, name, uri)| InventoryEntry {
                entry_type: rinx_inventory::EntryType::new(entry_type).expect("a type"),
                name: (*name).to_string(),
                priority: 1,
                uri: (*uri).to_string(),
                display_name: None,
            })
            .collect();
        ExternalInventory::new(
            InventoryName::new(name).expect("a name"),
            format!("https://{name}/"),
            Inventory {
                project: name.to_string(),
                version: String::new(),
                entries,
            },
        )
    }

    fn listed(parts: &str, name: &str) -> MarkdownTarget {
        MarkdownTarget::Inventory(InventoryFilter::new(parts, name))
    }

    #[test]
    fn test_an_inventory_filter_needs_one_address() {
        // Given
        let index = ProjectIndex {
            external_inventories: vec![
                inventory(
                    "py",
                    &[
                        ("py:function", "f", "f.html"),
                        ("std:label", "f", "f.html"),
                        ("std:label", "g", "g.html"),
                    ],
                ),
                inventory("other", &[("std:label", "g", "g.html")]),
            ],
            ..ProjectIndex::default()
        };

        // When / Then
        assert_eq!(
            resolved(&index, &listed("", "f")),
            Ok("external https://py/f.html".to_string())
        );
        assert_eq!(
            resolved(&index, &listed("oth*", "*")),
            Ok("external https://other/g.html".to_string())
        );
        assert_eq!(
            resolved(&index, &listed("", "g")),
            Err(BrokenLinkKind::AmbiguousInventoryLink {
                candidates: ["inv:py:std:label#g", "inv:other:std:label#g"]
                    .map(str::to_string)
                    .into()
            })
        );
        for parts in ["", "py", "p*", "no*"] {
            assert_eq!(
                resolved(&index, &listed(parts, "none")),
                Err(BrokenLinkKind::InventoryLink)
            );
        }
        assert_eq!(
            resolved(&index, &listed("absent", "f")),
            Err(BrokenLinkKind::UnknownInventory(
                InventoryName::new("absent").expect("a name")
            ))
        );
    }

    /// Labels of the namespace `a`, which the page is in, and of others.
    fn namespaces(listed: &[&str]) -> ProjectIndex {
        labels_in(
            listed,
            &[
                ("a", "sub/a.md", "own"),
                ("b", "b.md", "x"),
                ("b", "b.md", "own"),
                ("b", "b.md", "a b"),
                ("c", "c.md", "x"),
                ("", "d.md", "unnamed"),
            ],
        )
    }

    #[test]
    fn test_a_link_reaches_a_label_of_another_namespace() {
        // Given
        let index = namespaces(&[]);

        // When / Then
        for (target, expected) in [
            (name("own"), "label sub/a.md#own"),
            (name("b:own"), "label b.md#own"),
            (path("/b.md#own"), "place b.md#own"),
            (path("/d.md#unnamed"), "place d.md#unnamed"),
            (listed("b", "own"), "label b.md#own"),
            (listed("a", "own"), "label sub/a.md#own"),
            // Everything but the own namespace, as `:external:` has it.
            (listed("", "own"), "label b.md#own"),
            (listed("", "unnamed"), "label d.md#unnamed"),
            (listed("b:std:label", "a*"), "label b.md#a b"),
        ] {
            let found = resolved(&index, &target);
            assert_eq!(found.as_deref(), Ok(expected), "{target}");
        }
        assert_eq!(
            resolved(&index, &listed("", "x")),
            Err(BrokenLinkKind::AmbiguousInventoryLink {
                candidates: vec![
                    "inv:b:std:label#x".to_string(),
                    "inv:c:std:label#x".to_string()
                ]
            })
        );
        assert_eq!(
            resolved(&index, &listed("b:py", "own")),
            Err(BrokenLinkKind::InventoryLink)
        );
    }

    #[test]
    fn test_the_link_proposed_for_a_label_of_another_namespace_reaches_it() {
        // Given
        let index = namespaces(&[]);

        // When / Then
        for (written, proposed, target) in [
            ("unnamed", "write '{external:std:ref}`unnamed`'", None),
            (
                "a b",
                "write 'inv:b:std:label#a%20b'",
                Some(listed("b:std:label", "a b")),
            ),
            ("x", "write '#b:x', or write '#c:x'", Some(name("b:x"))),
        ] {
            let Err(BrokenLinkKind::Unprefixed { listing, .. }) = resolved(&index, &name(written))
            else {
                panic!("{written} needs a prefix");
            };
            assert_eq!(listing.how_to_prefix, proposed);
            let reached = target.map(|target| resolved(&index, &target).is_ok());
            assert_ne!(reached, Some(false), "{proposed}");
        }
        assert_eq!(
            resolved(&namespaces(&["std:label"]), &name("a b")),
            Ok("label b.md#a b".to_string())
        );
    }

    #[test]
    fn test_a_link_into_an_inventory_needs_the_type_listed_or_inv() {
        // Given
        let entries = [
            ("py:class", "dict", "d.html"),
            ("std:label", "a b", "a.html"),
        ];
        let site = |unprefixed: &[&str]| ProjectIndex {
            external_inventories: vec![inventory("py", &entries)],
            unprefixed_types: crate::test_support::unprefixed_types(unprefixed),
            ..ProjectIndex::default()
        };
        let (listing, bare) = (site(&["py"]), site(&[]));

        for target in [name("dict"), path("dict")] {
            // When
            let missed = resolved(&bare, &target);

            // Then
            assert_eq!(
                resolved(&listing, &target),
                Ok("external https://py/d.html".to_string())
            );
            let Err(BrokenLinkKind::Unprefixed { listing, .. }) = missed else {
                panic!("the type to list: {missed:?}");
            };
            assert_eq!(listing.how_to_prefix, "write 'inv:py:py:class#dict'");
            assert_eq!(listing.found_in[0].kind, "py:class");
        }
        assert_eq!(
            resolved(&bare, &listed("py:py:class", "dict")),
            Ok("external https://py/d.html".to_string())
        );
        assert_eq!(
            resolved(&bare, &path("nope")),
            Err(BrokenLinkKind::LinkToPath)
        );
    }

    #[test]
    fn test_a_link_finds_what_a_sphinx_project_disables_for_roles() {
        // Given
        let entries = [
            ("std:doc", "usage/roles", "r.html"),
            ("py:class", "dict", "d.html"),
        ];
        let index = ProjectIndex {
            external_inventories: vec![inventory("py", &entries)],
            unprefixed_types: rinx_index::UnprefixedTypes::not_disabled(&["*"]),
            ..ProjectIndex::default()
        };

        for (target, page) in [("usage/roles", "r.html"), ("dict", "d.html")] {
            for written in [name(target), path(target)] {
                // When
                let found = resolved(&index, &written);

                // Then
                assert_eq!(found, Ok(format!("external https://py/{page}")));
            }
        }
    }

    #[test]
    fn test_a_message_names_few_of_many_listings() {
        // Given
        let entries: Vec<_> = ["a", "b", "c", "d", "e"]
            .map(|name| ("std:label", name, name))
            .into();
        let index = ProjectIndex {
            external_inventories: vec![inventory("py", &entries)],
            ..ProjectIndex::default()
        };

        // When
        let missed = resolved(&index, &listed("", "*"));

        // Then
        let candidates = ["a", "b", "c"].map(|name| format!("inv:py:std:label#{name}"));
        let mut candidates = Vec::from(candidates);
        candidates.push("...".to_string());
        assert_eq!(
            missed,
            Err(BrokenLinkKind::AmbiguousInventoryLink { candidates })
        );
    }
}
