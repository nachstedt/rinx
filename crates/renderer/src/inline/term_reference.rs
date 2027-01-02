//! Glossary term (`:term:`) reference rendering.

use super::RefText;
use rinx_ast::{InventorySelector, TermName};
use rinx_index::{DefinitionKey, NamesView, TermLocation, TermLookup};

use super::external_link::write_external_link;
use crate::link::LinkWriter;
use crate::resolution::{
    ExternalHit, InventoryEntryTypes, TERM_ENTRY_TYPE, resolve_external, unresolved_kind,
};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget};

/// Renders a glossary term reference (`:term:`). Resolves the term via the project
/// index and emits a relative link with the appropriate CSS classes, then —
/// if no glossary of this site defines it — through the other sites'
/// inventories, and only then falls back to a broken link.
pub(super) fn render_inline_term_reference(
    html: &mut LinkWriter<'_>,
    reference: RefText<'_>,
    inventory: &InventorySelector,
    names: NamesView<'_>,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let RefText {
        display,
        target: term,
        link,
        span,
    } = reference;
    let inner_of = |text: &str| {
        format!(
            "<span class=\"xref std std-term\">{}</span>",
            html_escape::encode_text(text)
        )
    };
    let inner = inner_of(display);
    if !link {
        html.push_str(&inner);
        return;
    }
    match resolve_term(names, term, inventory) {
        TermResolution::Local(_, location) => {
            let href = term_href(location, doc_path);
            let href_attr = html_escape::encode_double_quoted_attribute(&href);
            html.write_link(
                format_args!("class=\"reference internal\" href=\"{href_attr}\""),
                inner,
            );
        }
        TermResolution::External(hit) => {
            write_external_link(html, &hit, doc_path, &inner_of(hit.shown(display, term)));
        }
        TermResolution::Unresolved(kind) => {
            html.write_broken_link("#", inner);
            broken_links.push(BrokenLink {
                kind,
                target: term.to_string(),
                span,
            });
        }
    }
}

/// What a `:term:` resolved to.
enum TermResolution<'a> {
    /// A term a glossary of this site defines, by its name there.
    Local(&'a TermName, &'a TermLocation),
    /// A term another site's inventory lists.
    External(ExternalHit<'a>),
    /// Nothing the reference may link to; why.
    Unresolved(BrokenLinkKind),
}

/// Resolves the glossary term `term` against this site, then — when no
/// glossary of it defines the term — against the other sites' inventories.
fn resolve_term<'a>(
    names: NamesView<'a>,
    term: &str,
    inventory: &InventorySelector,
) -> TermResolution<'a> {
    let local = if inventory.allows_local() {
        names.find_term(term)
    } else {
        TermLookup::Missing
    };
    // A term this site defines twice is refused rather than looked up in
    // another site.
    match local {
        TermLookup::Defined { name, location } => TermResolution::Local(name, location),
        TermLookup::Contested(documents) => {
            TermResolution::Unresolved(BrokenLinkKind::AmbiguousTarget {
                documents: documents.keys().cloned().collect(),
            })
        }
        TermLookup::SeveralCases(names) => {
            TermResolution::Unresolved(BrokenLinkKind::AmbiguousTermReference {
                candidates: names.iter().map(|name| name.as_str().to_string()).collect(),
            })
        }
        TermLookup::Missing => {
            let entry_types = InventoryEntryTypes::only(TERM_ENTRY_TYPE);
            resolve_external(names.index(), &entry_types, term, inventory).map_or_else(
                || {
                    TermResolution::Unresolved(unresolved_kind(
                        names.index(),
                        &entry_types,
                        term,
                        inventory,
                        BrokenLinkKind::TermReference,
                    ))
                },
                TermResolution::External,
            )
        }
    }
}

/// Where the `:term:` to `term`, written in the page at `doc_path`, leads —
/// `None` when [`render_inline_term_reference`] would draw it broken.
pub(super) fn term_target(
    names: NamesView<'_>,
    term: &str,
    inventory: &InventorySelector,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    match resolve_term(names, term, inventory) {
        TermResolution::Local(name, location) => Some(term_reference_target(name, location)),
        TermResolution::External(hit) => Some(ReferenceTarget::external(
            None,
            hit.inventory,
            hit.target,
            doc_path,
        )),
        TermResolution::Unresolved(_) => None,
    }
}

/// The glossary term `name`, defined at `location`, as a reference target —
/// shared with `:any:`.
pub(super) fn term_reference_target(name: &TermName, location: &TermLocation) -> ReferenceTarget {
    ReferenceTarget::in_document(
        name.as_str(),
        &location.doc_path,
        Some(location.anchor.clone()),
    )
    .defined_as(DefinitionKey::Term(name.clone()))
}

/// The href a page at `doc_path` links the glossary term at `location` by.
pub(super) fn term_href(location: &TermLocation, doc_path: &str) -> String {
    format!(
        "{}#{}",
        rinx_index::relative_doc_href(&location.doc_path, doc_path),
        location.anchor
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use crate::test_support::{names_mut, seen};
    use rinx_index::ProjectIndex;

    #[test]
    fn test_render_inline_term_reference_links_a_term_another_site_defines() {
        // Given
        let index = crate::test_support::index_linking_into_python();
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_term_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "bytecode",
                target: "bytecode",
                link: true,
                span: None,
            },
            &rinx_ast::InventorySelector::Any,
            seen(&index),
            "index.rst",
            &mut broken_links,
        );

        // Then
        assert_eq!(
            html,
            "<a class=\"reference external\" \
             href=\"https://docs.python.org/3/glossary.html#term-bytecode\" \
             title=\"(in Python v3.12)\"><span class=\"xref std std-term\">bytecode</span></a>"
        );
        assert!(broken_links.is_empty());
    }

    #[test]
    fn test_render_inline_term_reference_resolved_with_css_classes() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("widget"),
            TermLocation::new("glossary.rst", "term-widget"),
        );
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_term_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "widget",
                target: "widget",
                link: true,
                span: None,
            },
            &rinx_ast::InventorySelector::Any,
            seen(&index),
            "doc.rst",
            &mut broken_links,
        );

        // Then
        assert!(html.contains("class=\"reference internal\""));
        assert!(html.contains("href=\"glossary.html#term-widget\""));
        assert!(html.contains("class=\"xref std std-term\""));
        assert!(html.contains(">widget<"));
    }

    #[test]
    fn test_render_inline_term_reference_broken_link_when_term_not_found() {
        // Given
        let index = ProjectIndex::default();
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_term_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "unknown term",
                target: "unknown",
                link: true,
                span: None,
            },
            &rinx_ast::InventorySelector::Any,
            seen(&index),
            "doc.rst",
            &mut broken_links,
        );

        // Then
        assert!(html.contains("class=\"broken-link\""));
        assert!(html.contains("class=\"xref std std-term\""));
        assert!(html.contains(">unknown term<"));
        assert_eq!(
            broken_links,
            vec![BrokenLink {
                kind: BrokenLinkKind::TermReference,
                target: "unknown".to_string(),
                span: None,
            }]
        );
    }

    #[test]
    fn test_render_inline_term_reference_resolves_cross_directory_path() {
        // Given — document is two levels deep, glossary at root
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("api"),
            TermLocation::new("reference/glossary.rst", "term-api"),
        );
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_term_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "API",
                target: "api",
                link: true,
                span: None,
            },
            &rinx_ast::InventorySelector::Any,
            seen(&index),
            "guide/intro.rst",
            &mut broken_links,
        );

        // Then
        assert!(html.contains("href=\"../reference/glossary.html#term-api\""));
        assert!(html.contains(">API<"));
    }

    #[test]
    fn test_render_inline_term_reference_custom_display_differs_from_term() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_term_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "the env",
                target: "environment",
                link: true,
                span: None,
            },
            &rinx_ast::InventorySelector::Any,
            seen(&index),
            "doc.rst",
            &mut broken_links,
        );

        // Then
        assert!(html.contains("href=\"glossary.html#term-environment\""));
        assert!(html.contains(">the env<"));
    }
}
