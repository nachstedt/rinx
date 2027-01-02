//! Glossary term (`:term:`) reference rendering.

use super::RefText;
use rinx_ast::{InventorySelector, SourceFormat, TermName};
use rinx_index::{DefinitionKey, NamesView, TERM_TYPE, TermLocation, TermLookup};

use super::external_link::write_external_link;
use crate::link::LinkWriter;
use crate::resolution::{
    ExternalHit, Found, FullName, InventoryEntryTypes, Lookup, ambiguous, resolve_external, search,
    unless_in_another_namespace, unresolved_kind, way_by_role, without_prefix,
};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget};

/// Renders a glossary term reference (`:term:`): a link with the appropriate CSS
/// classes to the term that [`resolve_term`] finds, or a broken link.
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
        TermResolution::Local {
            location, prefix, ..
        } => {
            let href = term_href(location, doc_path);
            let href_attr = html_escape::encode_double_quoted_attribute(&href);
            html.write_link(
                format_args!("class=\"reference internal\" href=\"{href_attr}\""),
                inner_of(without_prefix(display, term, prefix)),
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
    /// A term a glossary of this site defines, by its name there, and the prefix
    /// that led to it.
    Local {
        name: &'a TermName,
        location: &'a TermLocation,
        prefix: Option<&'a str>,
    },
    /// A term another site's inventory lists.
    External(ExternalHit<'a>),
    /// Nothing the reference may link to; why.
    Unresolved(BrokenLinkKind),
}

/// Resolves the glossary term `term` against this site, then — when no
/// glossary of it that is searched defines the term — against the other sites'
/// inventories.
fn resolve_term<'a>(
    names: NamesView<'a>,
    term: &str,
    inventory: &InventorySelector,
) -> TermResolution<'a> {
    let entry_types = InventoryEntryTypes::only(TERM_TYPE);
    let in_step = |Lookup { step, name, prefix }: Lookup<'a, '_>| match step.find_term(name) {
        TermLookup::Missing => None,
        found => Some((found, prefix)),
    };
    let found = search(names, term, inventory, in_step, || {
        resolve_external(names.index(), &entry_types, term, inventory)
    });
    match found {
        Found::InSite((TermLookup::Defined { name, location }, prefix)) => TermResolution::Local {
            name,
            location,
            prefix,
        },
        Found::InSite((TermLookup::Contested(documents), _)) => {
            TermResolution::Unresolved(ambiguous(documents))
        }
        Found::InSite((TermLookup::SeveralCases(cases), prefix)) => {
            let prefix = prefix.map_or_else(String::new, |prefix| format!("{prefix}:"));
            let candidates = cases.iter();
            let candidates = candidates.map(|(name, _)| format!("{prefix}{}", name.as_str()));
            TermResolution::Unresolved(BrokenLinkKind::AmbiguousTermReference {
                candidates: candidates.collect(),
            })
        }
        Found::External(hit) => TermResolution::External(hit),
        Found::InSite((TermLookup::Missing, _)) | Found::Nothing => {
            TermResolution::Unresolved(missed_term(names, &entry_types, term, inventory))
        }
    }
}

/// What a `:term:` to `term` is reported as that leads nowhere.
fn missed_term(
    names: NamesView<'_>,
    entry_types: &InventoryEntryTypes,
    term: &str,
    inventory: &InventorySelector,
) -> BrokenLinkKind {
    unless_in_another_namespace(
        names,
        inventory,
        BrokenLinkKind::TermReference,
        |step| match step.find_term(term) {
            TermLookup::Defined { name, .. } => {
                vec![FullName::new(TERM_TYPE, "std:term", name.as_str())]
            }
            _ => Vec::new(),
        },
        // One term is written by the role that is there.
        |prefix, found| way_by_role("term", term, SourceFormat::Rst, prefix, found),
    )
    .unwrap_or_else(|missed| unresolved_kind(names.index(), entry_types, term, inventory, missed))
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
        TermResolution::Local { name, location, .. } => Some(term_reference_target(name, location)),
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
