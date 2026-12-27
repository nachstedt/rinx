//! What a toctree lists of a page it names: the page's titles and sections, and
//! the toctrees written among them, in the order of the page.
//!
//! Section numbers and every navigation list walk these, so that a number always
//! counts what the reader sees listed. As in Sphinx, a page is not one entry but
//! as many as stand at its top: several where it has several titles, and none
//! of its own where it has no title, so that its toctrees' entries take its place.

use crate::document_outline::{DocumentToctree, OutlineSection, ToctreeParent};
use crate::project_index::ProjectIndex;

/// One thing a toctree lists of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TocItem<'a> {
    /// The title of the page, which stands for the page itself. It is one of
    /// the outline's sections where the page has several titles.
    Title(Option<&'a OutlineSection>),
    Section(&'a OutlineSection),
    /// A toctree, whose entries are listed in its place.
    Toctree(&'a DocumentToctree),
}

impl ProjectIndex {
    /// What stands at the top of the page at `doc_path`, in none of its sections.
    #[must_use]
    pub fn toc_of_page(&self, doc_path: &str) -> Vec<TocItem<'_>> {
        let outline = self.document_outlines.get(doc_path);
        let title_section = outline.and_then(|outline| outline.title_section.as_ref());
        let titles = match outline {
            Some(outline) if title_section.is_some() => outline
                .sections
                .iter()
                .map(|section| {
                    if title_section == Some(&section.id) {
                        TocItem::Title(Some(section))
                    } else {
                        TocItem::Section(section)
                    }
                })
                .collect(),
            _ if self.document_titles.contains_key(doc_path) => vec![TocItem::Title(None)],
            _ => Vec::new(),
        };
        self.among_toctrees(titles, doc_path, &ToctreeParent::Page)
    }

    /// What stands directly in `section` of the page at `doc_path`; for `None`,
    /// under the page's lone title.
    #[must_use]
    pub fn toc_below<'a>(
        &'a self,
        doc_path: &str,
        section: Option<&'a OutlineSection>,
    ) -> Vec<TocItem<'a>> {
        let (sections, parent) = match section {
            Some(section) => (
                section.children.as_slice(),
                ToctreeParent::Section(section.id.clone()),
            ),
            None => (
                self.document_outlines
                    .get(doc_path)
                    .map_or(&[][..], |outline| &outline.sections),
                ToctreeParent::Title,
            ),
        };
        let sections = sections.iter().map(TocItem::Section).collect();
        self.among_toctrees(sections, doc_path, &parent)
    }

    /// `sections`, all those directly in `parent`, with the toctrees of the page
    /// at `doc_path` that were written between them.
    fn among_toctrees<'a>(
        &'a self,
        sections: Vec<TocItem<'a>>,
        doc_path: &str,
        parent: &ToctreeParent,
    ) -> Vec<TocItem<'a>> {
        let toctrees = self.toctrees.get(doc_path).into_iter().flatten();
        let mut toctrees = toctrees
            .filter(|toctree| toctree.place.parent == *parent)
            .peekable();
        let mut items = Vec::new();
        for (before, section) in sections.into_iter().enumerate() {
            while let Some(toctree) = toctrees.next_if(|it| it.place.sections_before <= before) {
                items.push(TocItem::Toctree(toctree));
            }
            items.push(section);
        }
        items.extend(toctrees.map(TocItem::Toctree));
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document_outline::{DocumentOutline, ToctreePlace};
    use rinx_ast::{SectionId, TocEntry, Toctree};

    fn section(title: &str, children: Vec<OutlineSection>) -> OutlineSection {
        OutlineSection {
            title: title.to_string(),
            id: SectionId::from_title(title),
            children,
        }
    }

    fn toctree(docname: &str, parent: ToctreeParent, sections_before: usize) -> DocumentToctree {
        DocumentToctree {
            toctree: Toctree {
                entries: vec![TocEntry::Document {
                    title: None,
                    docname: docname.to_string(),
                    span: None,
                }],
                ..Toctree::default()
            },
            place: ToctreePlace {
                parent,
                sections_before,
            },
        }
    }

    /// An index of the page `page.rst` with `title`, `sections` and `toctrees`.
    fn index_of(
        title: Option<&str>,
        sections: Vec<OutlineSection>,
        title_section: Option<SectionId>,
        toctrees: Vec<DocumentToctree>,
    ) -> ProjectIndex {
        let path = "page.rst".to_string();
        let mut index = ProjectIndex::default();
        if let Some(title) = title {
            index
                .document_titles
                .insert(path.clone(), title.to_string());
        }
        let outline = DocumentOutline {
            sections,
            title_section,
            object_sections: Vec::new(),
        };
        index.document_outlines.insert(path.clone(), outline);
        index.toctrees.insert(path, toctrees);
        index
    }

    /// The titles of the sections and the pages of the toctrees in `items`; the
    /// title of the page starts with a `*`.
    fn names(items: &[TocItem<'_>]) -> Vec<String> {
        let name = |item: &TocItem<'_>| match item {
            TocItem::Title(section) => format!("*{}", section.map_or("", |it| &it.title)),
            TocItem::Section(section) => section.title.clone(),
            TocItem::Toctree(placed) => match &placed.toctree.entries[0] {
                TocEntry::Document { docname, .. } => docname.clone(),
                entry => panic!("a document: {entry:?}"),
            },
        };
        items.iter().map(name).collect()
    }

    #[test]
    fn test_toctrees_stand_among_the_sections_of_a_page_with_a_lone_title() {
        // Given
        let one = ToctreeParent::Section(SectionId::from_title("One"));
        let sections = vec![section("One", vec![section("Sub", vec![])])];
        let toctrees = vec![
            toctree("above", ToctreeParent::Page, 0),
            toctree("first", ToctreeParent::Title, 0),
            toctree("in-one", one.clone(), 0),
            toctree("below-sub", one, 1),
            toctree("last", ToctreeParent::Title, 1),
            toctree("outside", ToctreeParent::Page, 1),
        ];
        let index = index_of(Some("Page"), sections, None, toctrees);
        let one = &index.document_outlines["page.rst"].sections[0];

        // When
        let page = index.toc_of_page("page.rst");
        let title = index.toc_below("page.rst", None);
        let section = index.toc_below("page.rst", Some(one));

        // Then
        assert_eq!(names(&page), ["above", "*", "outside"]);
        assert_eq!(names(&title), ["first", "One", "last"]);
        assert_eq!(names(&section), ["in-one", "Sub", "below-sub"]);
    }

    #[test]
    fn test_several_titles_and_the_toctrees_between_them_stand_side_by_side() {
        // Given
        let sections = vec![section("A", vec![]), section("B", vec![])];
        let title = Some(SectionId::from_title("A"));
        let toctrees = vec![toctree("above", ToctreeParent::Page, 0)];
        let index = index_of(Some("A"), sections, title, toctrees);

        // When
        let page = index.toc_of_page("page.rst");

        // Then
        assert_eq!(names(&page), ["above", "*A", "B"]);
    }

    #[test]
    fn test_a_page_without_a_title_consists_of_its_toctrees() {
        // Given
        let toctrees = vec![toctree("sub", ToctreeParent::Page, 0)];
        let index = index_of(None, vec![], None, toctrees);

        // When
        let page = index.toc_of_page("page.rst");

        // Then
        assert_eq!(names(&page), ["sub"]);
        assert_eq!(index.toc_of_page("other.rst"), []);
    }

    #[test]
    fn test_among_toctrees_takes_those_of_the_parent() {
        // Given
        let toctrees = vec![
            toctree("one", ToctreeParent::Title, 0),
            toctree("two", ToctreeParent::Page, 0),
        ];
        let index = index_of(Some("Page"), vec![], None, toctrees);

        // When
        let items = index.among_toctrees(Vec::new(), "page.rst", &ToctreeParent::Title);

        // Then
        assert_eq!(names(&items), ["one"]);
    }
}
