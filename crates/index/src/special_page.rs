use rinx_ast::TargetName;

use crate::{DomainIndex, NamesView};

/// A page the build writes that no document is — `genindex.html`, or a domain
/// index such as `py-modindex.html` — as the label a `:ref:` or `:any:` names
/// it by.
///
/// Sphinx predefines these labels (`StandardDomain.initial_data['labels']`,
/// plus one per domain index from `Domain.setup`), so a document can write
/// `` :ref:`genindex` `` without defining anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialPage {
    /// Where the page is written, relative to the site root.
    pub path: &'static str,
    /// What a bare `:ref:` to it shows, as Sphinx spells it.
    pub title: &'static str,
}

/// The general index, which every site writes.
const GENINDEX: SpecialPage = SpecialPage {
    path: "genindex.html",
    title: "Index",
};

/// The search page, which a site writes unless its `search` is off.
pub const SEARCH_PAGE: SpecialPage = SpecialPage {
    path: "search.html",
    title: "Search Page",
};

/// Every label naming a special page, some of which a site may not write.
const LABELS: [&str; 4] = ["genindex", "modindex", "py-modindex", "search"];

impl NamesView<'_> {
    /// Every special page this site writes, with the label naming it: those
    /// [`Self::special_page`] finds, so none whose label a document defines.
    pub fn special_pages(self) -> impl Iterator<Item = (&'static str, SpecialPage)> {
        LABELS
            .into_iter()
            .filter_map(move |label| Some((label, self.special_page(&TargetName::new(label))?)))
    }

    /// The special page the label `name` names, if this site writes it.
    ///
    /// `genindex` always exists. `modindex` — Sphinx's generic spelling,
    /// titled "Module Index" — and `py-modindex` exist only for a site whose
    /// `domain_indices` enables the Python Module Index: Sphinx predefines
    /// them unconditionally and links a page it may never write, where this
    /// build reports the link broken instead. `search` exists only for a site
    /// with [`ProjectIndex::search`](crate::ProjectIndex::search), for the same reason.
    ///
    /// A label of the page's own namespace wins over a special page of its name,
    /// which is `None` here then. One contested there does not, nor does one of
    /// another namespace, so that including a module changes no such link.
    #[must_use]
    pub fn special_page(self, name: &TargetName) -> Option<SpecialPage> {
        if self.own_label(name).is_some() {
            return None;
        }
        let modindex = DomainIndex::PyModindex;
        match name.as_str() {
            "genindex" => Some(GENINDEX),
            "modindex" if self.index().domain_indices.contains(&modindex) => Some(SpecialPage {
                path: modindex.page_path(),
                title: "Module Index",
            }),
            "py-modindex" if self.index().domain_indices.contains(&modindex) => Some(SpecialPage {
                path: modindex.page_path(),
                title: modindex.title(),
            }),
            "search" if self.index().search => Some(SEARCH_PAGE),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProjectIndex;
    use crate::test_support::{names_mut, seen};

    fn index_with_modindex() -> ProjectIndex {
        ProjectIndex {
            domain_indices: [DomainIndex::PyModindex].into(),
            ..ProjectIndex::default()
        }
    }

    #[test]
    fn test_special_page_always_knows_the_general_index() {
        // Given
        let index = ProjectIndex::default();

        // When / Then
        assert_eq!(
            seen(&index).special_page(&TargetName::new("genindex")),
            Some(SpecialPage {
                path: "genindex.html",
                title: "Index",
            })
        );
    }

    #[test]
    fn test_special_page_knows_both_module_index_labels_when_enabled() {
        // Given
        let index = index_with_modindex();

        // When / Then — the titles Sphinx 9.1 gives them
        assert_eq!(
            seen(&index).special_page(&TargetName::new("modindex")),
            Some(SpecialPage {
                path: "py-modindex.html",
                title: "Module Index",
            })
        );
        assert_eq!(
            seen(&index).special_page(&TargetName::new("py-modindex")),
            Some(SpecialPage {
                path: "py-modindex.html",
                title: "Python Module Index",
            })
        );
    }

    #[test]
    fn test_special_page_knows_no_module_index_the_site_does_not_write() {
        // Given
        let index = ProjectIndex::default();

        // When / Then
        assert_eq!(
            seen(&index).special_page(&TargetName::new("modindex")),
            None
        );
        assert_eq!(
            seen(&index).special_page(&TargetName::new("py-modindex")),
            None
        );
    }

    #[test]
    fn test_special_page_knows_the_search_page_when_the_site_has_search() {
        // Given
        let index = ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        };

        // When / Then — the title Sphinx gives it
        assert_eq!(
            seen(&index).special_page(&TargetName::new("search")),
            Some(SpecialPage {
                path: "search.html",
                title: "Search Page",
            })
        );
    }

    #[test]
    fn test_special_page_gives_way_to_a_label_one_document_defines() {
        // Given
        let mut defined = ProjectIndex::default();
        names_mut(&mut defined)
            .targets
            .insert(TargetName::new("genindex"), "guide.rst".to_string());
        let mut contested = ProjectIndex::default();
        names_mut(&mut contested)
            .ambiguous_definitions
            .targets
            .insert(
                TargetName::new("genindex"),
                ["a.rst".to_string(), "b.rst".to_string()].into(),
            );

        // When / Then
        let name = TargetName::new("genindex");
        assert_eq!(seen(&defined).special_page(&name), None);
        assert!(seen(&contested).special_page(&name).is_some());
    }

    #[test]
    fn test_special_pages_lists_those_the_site_writes() {
        // Given
        let mut all = index_with_modindex();
        all.search = true;
        let labels = |index: &ProjectIndex| -> Vec<&str> {
            seen(index)
                .special_pages()
                .map(|(label, _)| label)
                .collect()
        };

        // When / Then
        assert_eq!(labels(&all), LABELS);
        assert_eq!(labels(&ProjectIndex::default()), ["genindex"]);
    }

    #[test]
    fn test_special_page_knows_nothing_else() {
        // Given — a site without search
        let index = index_with_modindex();

        // When / Then
        assert_eq!(seen(&index).special_page(&TargetName::new("search")), None);
        assert_eq!(seen(&index).special_page(&TargetName::new("install")), None);
    }
}
