//! The places within a document that a Markdown link names: a heading by its
//! slug or its id, or a label.
//!
//! The project index says where they are, but for two things only the page being
//! rendered knows: which ids its rubrics have, and where a label is that
//! another document defines as well. The index gives such a label to none, but
//! on its own page it stands for the place there, as in MyST-Parser.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use rinx_ast::{
    Directive, Document, DocumentAnchors, ExplicitTargetKind, Node, SectionId, SourceFormat,
    TargetName, duplicate_explicit_targets, explicit_targets, for_each_target_title, title_text,
    walk_nodes, walk_nodes_with_siblings,
};
use rinx_index::{DefinitionKey, Label, LinkedHeading, NamesView, OutlineSection, ProjectIndex};

/// One place in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkPlace {
    /// The document, by its path.
    pub doc_path: String,
    /// The `id` a link leads to.
    pub id: String,
    /// What a link without a text shows, if the place has a title.
    pub title: Option<String>,
    /// The definition this is.
    pub definition: Option<DefinitionKey>,
}

/// The ids of a document that a link may write, each with the title of what
/// carries it.
type TitlesById = BTreeMap<String, Option<String>>;

/// Finds places for the links of one page, in it and in other documents.
pub(crate) struct LinkPlaces<'a> {
    names: NamesView<'a>,
    /// The page's document, when it is at hand.
    page: Option<&'a Document>,
    /// What only the page knows, once a link asked for it.
    own: OnceCell<OwnPlaces>,
    /// The labels of each document, once a link asked for an id.
    labels: OnceCell<BTreeMap<&'a str, Vec<Label<'a>>>>,
    /// The ids of the documents asked for so far.
    ids: RefCell<BTreeMap<String, Rc<TitlesById>>>,
}

/// What the index does not know about the page being rendered.
#[derive(Debug, Default)]
struct OwnPlaces {
    /// The ids of its sections and of its headings that start none.
    ids: TitlesById,
    /// The labels it defines, once each, with their ids and titles.
    labels: BTreeMap<TargetName, (String, Option<String>)>,
}

impl OwnPlaces {
    /// Reads the places of `document`.
    fn of(document: &Document) -> Self {
        let nodes = &document.nodes;
        let anchors = DocumentAnchors::of(nodes);
        let mut ids = TitlesById::new();
        for (heading, id) in anchors.section_headings(nodes) {
            if let Node::Heading { text, .. } = heading {
                ids.insert(id.as_str().to_string(), Some(title_text(text, id.as_str())));
            }
        }
        walk_nodes(nodes, &mut |node| {
            if let Node::Directive {
                directive: Directive::Rubric(rubric),
                ..
            } = node
                && let Some(id) = anchors.rubric(rubric)
            {
                let title = title_text(&rubric.title, id.as_str());
                ids.insert(id.as_str().to_string(), Some(title));
            }
        });
        Self {
            ids,
            labels: own_labels(nodes, &anchors),
        }
    }
}

/// Each label that `nodes`, a document's, define once, with its id and title.
/// An entity is none: which document's it is, the index decides.
fn own_labels(
    nodes: &[Node],
    anchors: &DocumentAnchors,
) -> BTreeMap<TargetName, (String, Option<String>)> {
    let targets = explicit_targets(nodes);
    let duplicates = duplicate_explicit_targets(&targets);
    let mut labels: BTreeMap<TargetName, (String, Option<String>)> = targets
        .iter()
        .filter(|target| {
            matches!(
                target.kind,
                ExplicitTargetKind::Internal | ExplicitTargetKind::Inline
            ) && !duplicates.contains_key(&target.name)
        })
        .map(|target| {
            let id = anchors.target(&target.name).to_string();
            (target.name.clone(), (id, None))
        })
        .collect();
    walk_nodes_with_siblings(nodes, &mut |siblings, index| {
        if index == 0 {
            for_each_target_title(siblings, &mut |name, title| {
                if let Some((_, shown)) = labels.get_mut(name) {
                    *shown = Some(title.to_string());
                }
            });
        }
    });
    labels
}

impl<'a> LinkPlaces<'a> {
    /// The places that `index` knows, and those of `page`, the document being
    /// rendered.
    pub(crate) fn new(names: NamesView<'a>, page: Option<&'a Document>) -> Self {
        Self {
            names,
            page,
            own: OnceCell::new(),
            labels: OnceCell::new(),
            ids: RefCell::default(),
        }
    }

    /// The path by which the index knows `document`: the page being rendered is
    /// often named without its suffix, as the site rule does.
    pub(crate) fn indexed_path<'s>(&'s self, document: &'s str) -> &'s str {
        self.page
            .map(|page| page.path.as_str())
            .filter(|path| SourceFormat::docname(path) == SourceFormat::docname(document))
            .unwrap_or(document)
    }

    /// What only the page knows, when it is the document at `doc_path`.
    fn own(&self, doc_path: &str) -> Option<&OwnPlaces> {
        let page = self.page.filter(|page| page.path == doc_path)?;
        Some(self.own.get_or_init(|| OwnPlaces::of(page)))
    }

    /// The label `name` of the document at `doc_path`, when other documents of its
    /// namespace define one of that name too, which leaves it out of the index.
    pub(crate) fn contested_label(&self, doc_path: &str, name: &TargetName) -> Option<LinkPlace> {
        let index = self.names.index();
        index
            .names_seen_in(doc_path)
            .own_contested_label(name)
            .filter(|claimants| claimants.contains(doc_path))?;
        let (id, title) = self.own(doc_path)?.labels.get(name)?;
        Some(LinkPlace {
            doc_path: doc_path.to_string(),
            id: id.clone(),
            title: title.clone(),
            definition: Some(DefinitionKey::Label(name.clone())),
        })
    }

    /// The heading of the document at `doc_path` that has the slug `slug`.
    pub(crate) fn slug(&self, doc_path: &str, slug: &str) -> Option<LinkPlace> {
        let LinkedHeading { id, title } =
            self.names.index().heading_slugs.get(doc_path)?.get(slug)?;
        Some(LinkPlace::of_heading(doc_path, id, Some(title.clone())))
    }

    /// The heading or label of the document at `doc_path` that carries `id`.
    pub(crate) fn id(&self, doc_path: &str, id: &str) -> Option<LinkPlace> {
        let own = self.own(doc_path).and_then(|own| own.ids.get(id));
        let title = match own {
            Some(title) => title.clone(),
            None => self.ids_of(doc_path).get(id)?.clone(),
        };
        Some(LinkPlace::of_heading(doc_path, id, title))
    }

    /// The label of the document at `doc_path` whose id is `id`.
    pub(crate) fn label_with_id(&self, doc_path: &str, id: &str) -> Option<Label<'a>> {
        let labels = self
            .labels
            .get_or_init(|| labels_by_document(self.names.index()));
        let mut labels = labels.get(doc_path)?.iter().copied();
        labels.find(|label| label.anchor() == id)
    }

    /// The ids the index knows of the document at `doc_path`.
    fn ids_of(&self, doc_path: &str) -> Rc<TitlesById> {
        let mut documents = self.ids.borrow_mut();
        if let Some(ids) = documents.get(doc_path) {
            return Rc::clone(ids);
        }
        let labels = self
            .labels
            .get_or_init(|| labels_by_document(self.names.index()));
        let labels = labels.get(doc_path).map_or(&[][..], Vec::as_slice);
        let ids = Rc::new(indexed_ids(self.names.index(), doc_path, labels));
        documents.insert(doc_path.to_string(), Rc::clone(&ids));
        ids
    }
}

impl LinkPlace {
    /// The place that `id` is in the document at `doc_path`, a section's as far
    /// as it can be one.
    fn of_heading(doc_path: &str, id: &str, title: Option<String>) -> Self {
        Self {
            doc_path: doc_path.to_string(),
            id: id.to_string(),
            title,
            definition: SectionId::from_normalized(id).map(DefinitionKey::Section),
        }
    }
}

/// The labels that `index` lists, whatever their namespace, by the document that
/// defines them.
fn labels_by_document(index: &ProjectIndex) -> BTreeMap<&str, Vec<Label<'_>>> {
    let mut labels: BTreeMap<&str, Vec<Label<'_>>> = BTreeMap::new();
    for (namespace, _) in index.names_by_namespace() {
        for label in index.names_seen_from(namespace).own_labels() {
            labels.entry(label.doc_path()).or_default().push(label);
        }
    }
    labels
}

/// The ids that `index` knows of the document at `doc_path`: those of its
/// sections, its title and its labels, which are `labels`.
fn indexed_ids(index: &ProjectIndex, doc_path: &str, labels: &[Label<'_>]) -> TitlesById {
    let mut ids = TitlesById::new();
    for label in labels {
        let title = label.title().map(str::to_string);
        ids.insert(label.anchor().to_string(), title);
    }
    if let Some(LinkedHeading { id, title }) = index.title_headings.get(doc_path) {
        ids.insert(id.clone(), Some(title.clone()));
    }
    let outline = index.document_outlines.get(doc_path);
    let mut waiting: Vec<&OutlineSection> = outline
        .into_iter()
        .flat_map(|outline| outline.sections.iter().chain(&outline.object_sections))
        .collect();
    while let Some(section) = waiting.pop() {
        ids.insert(section.id.as_str().to_string(), Some(section.title.clone()));
        waiting.extend(&section.children);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{names_mut, own_label, seen};
    use rinx_index::DocumentOutline;
    use rinx_index::ProjectIndex;

    /// The page `a.md` of `source`.
    fn page(source: &str) -> Document {
        rinx_parser::parse("a.md", source, &rinx_parser::ParseCtx::default()).document
    }

    fn section(id: &str, title: &str, children: Vec<OutlineSection>) -> OutlineSection {
        OutlineSection {
            title: title.to_string(),
            id: SectionId::from_normalized(id).expect("a section's id"),
            children,
        }
    }

    /// An index in which `b.md` has a title, two sections and a label, and
    /// `a.md` a label.
    fn index() -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for (name, document) in [("one", "a.md"), ("Two B", "b.md")] {
            names_mut(&mut index)
                .targets
                .insert(TargetName::new(name), document.to_string());
        }
        names_mut(&mut index)
            .target_anchors
            .insert(TargetName::new("Two B"), "two-b".to_string());
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("Two B"), "Two".to_string());
        index.title_headings.insert(
            "b.md".to_string(),
            LinkedHeading {
                id: "title".to_string(),
                title: "Title".to_string(),
            },
        );
        let nested = section("s-2", "S 2", Vec::new());
        index.document_outlines.insert(
            "b.md".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("s-1", "S 1", vec![nested])],
            },
        );
        index
    }

    fn found(place: Option<LinkPlace>) -> Option<(String, Option<String>)> {
        place.map(|place| (place.id, place.title))
    }

    fn titled(id: &str, title: Option<&str>) -> (String, Option<String>) {
        (id.to_string(), title.map(str::to_string))
    }

    #[test]
    fn test_labels_by_document_lists_each_documents_own() {
        // Given
        let index = index();

        // When
        let labels = labels_by_document(&index);

        // Then
        let one = own_label(&index, "one");
        let two = own_label(&index, "Two B");
        assert_eq!(
            labels,
            BTreeMap::from([("a.md", vec![one]), ("b.md", vec![two])])
        );
    }

    #[test]
    fn test_label_with_id_finds_a_label_of_the_document() {
        // Given
        let index = index();
        let places = LinkPlaces::new(seen(&index), None);

        // When / Then
        let two = own_label(&index, "Two B");
        assert_eq!(places.label_with_id("b.md", "two-b"), Some(two));
        assert_eq!(places.label_with_id("a.md", "two-b"), None);
        assert_eq!(places.label_with_id("b.md", "s-1"), None);
    }

    #[test]
    fn test_indexed_ids_has_labels_the_title_and_sections_however_deep() {
        // Given
        let index = index();
        let label = own_label(&index, "Two B");

        // When
        let ids = indexed_ids(&index, "b.md", &[label]);

        // Then
        let expected = [
            ("s-1", "S 1"),
            ("s-2", "S 2"),
            ("title", "Title"),
            ("two-b", "Two"),
        ];
        assert_eq!(
            ids,
            expected
                .map(|(id, title)| (id.to_string(), Some(title.to_string())))
                .into()
        );
    }

    #[test]
    fn test_id_finds_places_of_any_document_and_rubrics_of_the_page() {
        // Given
        let index = index();
        let page = page("# A\n\n> ## Quoted\n");
        let places = LinkPlaces::new(seen(&index), Some(&page));

        // When / Then
        assert_eq!(
            found(places.id("b.md", "s-2")),
            Some(titled("s-2", Some("S 2")))
        );
        assert_eq!(found(places.id("b.md", "nothing")), None);
        assert_eq!(found(places.id("a.md", "one")), Some(titled("one", None)));
        assert_eq!(
            found(places.id("a.md", "quoted")),
            Some(titled("quoted", Some("Quoted")))
        );
        assert_eq!(found(places.id("c.md", "one")), None);
        assert_eq!(
            found(LinkPlaces::new(seen(&index), None).id("a.md", "quoted")),
            None
        );
    }

    #[test]
    fn test_indexed_path_completes_the_name_of_the_page_only() {
        // Given
        let index = ProjectIndex::default();
        let page = page("a");
        let places = LinkPlaces::new(seen(&index), Some(&page));

        // When / Then
        assert_eq!(places.indexed_path("a"), "a.md");
        assert_eq!(places.indexed_path("a.md"), "a.md");
        assert_eq!(places.indexed_path("b"), "b");
        assert_eq!(LinkPlaces::new(seen(&index), None).indexed_path("a"), "a");
    }

    #[test]
    fn test_ids_of_a_document_are_read_once() {
        // Given
        let index = index();
        let places = LinkPlaces::new(seen(&index), None);

        // When
        let first = places.ids_of("b.md");
        let second = places.ids_of("b.md");

        // Then
        assert!(Rc::ptr_eq(&first, &second));
    }

    #[test]
    fn test_slug_leads_to_the_id_its_heading_has() {
        // Given
        let mut index = index();
        let heading = LinkedHeading {
            id: "s-1".to_string(),
            title: "S 1".to_string(),
        };
        index.heading_slugs.insert(
            "b.md".to_string(),
            BTreeMap::from([("s1".to_string(), heading)]),
        );
        let places = LinkPlaces::new(seen(&index), None);

        // When / Then
        let place = places.slug("b.md", "s1").expect("a heading");
        assert_eq!(
            place.definition,
            SectionId::from_normalized("s-1").map(DefinitionKey::Section)
        );
        assert_eq!(found(Some(place)), Some(titled("s-1", Some("S 1"))));
        assert_eq!(found(places.slug("b.md", "s-1")), None);
        assert_eq!(found(places.slug("a.md", "s1")), None);
    }

    #[test]
    fn test_a_contested_label_is_found_on_the_page_that_defines_it() {
        // Given
        let mut index = index();
        let name = TargetName::new("dup");
        names_mut(&mut index)
            .ambiguous_definitions
            .targets
            .insert(name.clone(), ["a.md", "b.md"].map(str::to_string).into());
        let page = page("(dup)=\n# Title *of* it\n");
        let places = LinkPlaces::new(seen(&index), Some(&page));

        // When / Then
        let place = places.contested_label("a.md", &name);
        assert_eq!(found(place), Some(titled("dup", Some("Title of it"))));
        // What only that page knows, no other can say.
        assert_eq!(places.contested_label("b.md", &name), None);
        assert_eq!(places.contested_label("c.md", &name), None);
        assert_eq!(
            places.contested_label("a.md", &TargetName::new("one")),
            None
        );
    }

    #[test]
    fn test_own_labels_leaves_out_what_the_page_defines_twice() {
        // Given
        let page = page("(one)=\n(two)=\n# T\n\n(dup)=\na\n\n(dup)=\nb\n\n(Four)=\nc\n");

        // When
        let labels = own_labels(&page.nodes, &DocumentAnchors::of(&page.nodes));

        // Then
        let title = Some("T".to_string());
        assert_eq!(
            labels,
            BTreeMap::from([
                (TargetName::new("one"), ("one".to_string(), title.clone())),
                (TargetName::new("two"), ("two".to_string(), title)),
                (TargetName::new("Four"), ("four".to_string(), None)),
            ])
        );
    }

    #[test]
    fn test_own_places_are_those_of_the_page_only() {
        // Given
        let index = ProjectIndex::default();
        let page = page("# A b\n\n## C\n\n(d)=\n> ### E\n");
        let places = LinkPlaces::new(seen(&index), Some(&page));

        // When
        let own = places.own("a.md").expect("the page");

        // Then
        let ids: Vec<_> = own.ids.keys().map(String::as_str).collect();
        assert_eq!(ids, ["a-b", "c", "e"]);
        assert!(own.labels.contains_key(&TargetName::new("d")));
        assert!(places.own("b.md").is_none());
    }

    #[test]
    fn test_a_place_whose_id_no_section_can_have_has_no_definition() {
        // Given / When
        let slug = LinkPlace::of_heading("a.md", "\u{e4}_1", None);

        // Then
        assert_eq!(slug.id, "\u{e4}_1");
        assert_eq!(slug.definition, None);
    }
}
