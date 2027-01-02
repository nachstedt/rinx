//! What a site defines and where: its documents, glossary terms and domain
//! objects, each with the page and anchor a link to it uses.
//!
//! Both files listing a whole site read it here — `objects.inv`
//! ([`super::inventory`]) and `search_symbols.js`
//! ([`super::search_symbols`]). The anchors come from the functions the
//! renderer writes its links with (`relative_doc_href`,
//! `domain_object_anchor`), so neither can point where a page's own link
//! would not.

use std::borrow::Cow;

use rinx_ast::{Namespace, ObjectType, TermName};
use rinx_index::{ProjectIndex, relative_doc_href};

/// A named place on one of the site's pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SiteTarget<'a> {
    pub name: &'a str,
    pub doc_path: &'a str,
    /// The `id` of the element, without `#`.
    pub anchor: Cow<'a, str>,
}

impl<'a> SiteTarget<'a> {
    /// The definition of the domain object `name` in `doc_path`.
    pub(super) fn object(object_type: ObjectType, name: &'a str, doc_path: &'a str) -> Self {
        Self {
            name,
            doc_path,
            anchor: rinx_ast::domain_object_anchor(object_type, name).into(),
        }
    }

    /// Where the target is, relative to the site root.
    pub(super) fn uri(&self) -> String {
        format!("{}#{}", page_uri(self.doc_path), self.anchor)
    }
}

/// The address of a document's page, relative to the site root.
pub(super) fn page_uri(doc_path: &str) -> String {
    relative_doc_href(doc_path, "")
}

/// Every document, titled or not, sorted; `page_order` is still read so an
/// index written before `documents` existed loses nothing.
pub(super) fn document_paths(index: &ProjectIndex) -> Vec<&str> {
    let mut paths: Vec<&str> = index
        .document_titles
        .keys()
        .chain(&index.documents)
        .chain(&index.page_order)
        .map(String::as_str)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

/// Every glossary term of `namespace`, named as its glossary spells it.
pub(super) fn terms<'a>(
    index: &'a ProjectIndex,
    namespace: &Namespace,
) -> impl Iterator<Item = (&'a TermName, SiteTarget<'a>)> {
    let terms = index.names_seen_from(namespace).own_terms();
    terms.map(|(term, location)| {
        let target = SiteTarget {
            name: term.as_str(),
            doc_path: &location.doc_path,
            anchor: location.anchor.as_str().into(),
        };
        (term, target)
    })
}

/// Every domain object and `.. option::` of `namespace` that one document defines,
/// under each of its object types, named as its definition spelled it — Sphinx
/// resolves these names case-sensitively, so `PyObject_Malloc` and
/// `PyObject_MALLOC` are two.
pub(super) fn objects<'a>(
    index: &'a ProjectIndex,
    namespace: &Namespace,
) -> impl Iterator<Item = (ObjectType, SiteTarget<'a>)> {
    let objects = index.names_seen_from(namespace).own_objects();
    objects.flat_map(|(name, types)| {
        types.iter().map(move |(object_type, doc_path)| {
            let target = SiteTarget::object(*object_type, name.as_str(), doc_path);
            (*object_type, target)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;
    use rinx_ast::{CObjectType, PyObjectType, TermName};
    use rinx_index::TermLocation;

    #[test]
    fn test_page_uri_swaps_the_extension() {
        // Given / When / Then
        assert_eq!(page_uri("guide/install.rst"), "guide/install.html");
    }

    #[test]
    fn test_document_paths_lists_each_document_once() {
        // Given — one titled and in page order, one an orphan without a title
        let mut index = ProjectIndex {
            page_order: vec!["b.rst".to_string()],
            ..ProjectIndex::default()
        };
        index
            .document_titles
            .insert("b.rst".to_string(), "B".to_string());
        index.documents.insert("b.rst".to_string());
        index.documents.insert("a.rst".to_string());

        // When / Then
        assert_eq!(document_paths(&index), ["a.rst", "b.rst"]);
    }

    #[test]
    fn test_terms_are_at_their_recorded_anchor() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("GIL"),
            TermLocation::new("glossary.rst", "term-GIL"),
        );

        // When
        let uris: Vec<String> = terms(&index, &Namespace::UNNAMED)
            .map(|(_, term)| term.uri())
            .collect();

        // Then
        assert_eq!(uris, ["glossary.html#term-GIL"]);
    }

    #[test]
    fn test_objects_lists_a_name_under_each_of_its_types() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "add",
            "c.rst",
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "add",
            "m.rst",
        );

        // When
        let uris: Vec<String> = objects(&index, &Namespace::UNNAMED)
            .map(|(_, object)| object.uri())
            .collect();

        // Then
        assert_eq!(uris, ["c.html#c:function:add", "m.html#c:macro:add"]);
    }

    #[test]
    fn test_object_is_at_the_anchor_its_definition_renders_with() {
        // Given / When
        let object = SiteTarget::object(
            ObjectType::Py(PyObjectType::Class),
            "pkg.Greeter",
            "api/pkg.rst",
        );

        // Then
        assert_eq!(object.anchor, "py:class:pkg.Greeter");
        assert_eq!(object.uri(), "api/pkg.html#py:class:pkg.Greeter");
    }
}
