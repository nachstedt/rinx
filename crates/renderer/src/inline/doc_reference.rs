//! `:doc:` reference rendering, and the link to a whole document that
//! `:any:` draws the same way.

use std::fmt::Write as _;

use rinx_ast::{InventorySelector, Span};
use rinx_index::{ProjectIndex, relative_doc_href};

use super::external_link::write_external_link;
use crate::link::LinkWriter;
use crate::resolution::{
    DOC_ENTRY_TYPE, ExternalHit, InventoryEntryTypes, resolve_document, resolve_external,
    unless_path_fault, unresolved_kind,
};
use crate::{BrokenLink, BrokenLinkKind, PathConstruct, ReferenceTarget};

/// What Sphinx shows for a document that has no title.
const NO_TITLE: &str = "<no title>";

/// A `:doc:` as the author wrote it.
///
/// Not a [`super::RefText`], for the reason [`super::reference::LabelRef`]
/// is not: a bare `:doc:` shows the target document's title, which only the
/// index knows.
#[derive(Debug, Clone, Copy)]
pub(super) struct DocRef<'a> {
    /// The explicit title of the `Title <doc>` form, if one was written.
    pub title: Option<&'a str>,
    /// The document name as written, relative or `/`-absolute.
    pub target: &'a str,
    /// `false` for the `!` form, which is never looked up.
    pub link: bool,
    /// Where the role was written, when the parser could place it.
    pub span: Option<Span>,
    /// Which sites may hold the document — see [`InventorySelector`].
    pub inventory: &'a InventorySelector,
    /// The document the role is written in, which a relative name is resolved
    /// from — another one than the page's in copied content.
    pub written_in: &'a str,
}

/// Renders a `:doc:` reference: a link to the document it names, showing the
/// explicit title, else the document's own title, else `<no title>`.
///
/// Another site's inventory is searched only when the role asks for it with
/// an `:external:` prefix. A bare `:doc:` is this site's alone, as it is in
/// Sphinx, whose `intersphinx_disabled_reftypes` leaves `std:doc` out by
/// default — a document name like `index` is too generic to guess at. Listing
/// `std:doc` in `unprefixed_types` changes nothing here, since a page is found
/// by a path, and the list is for names.
///
/// `:external+name:` also takes the name of a module of the site, whose pages it
/// then names from that module's root: the same link works whether that project
/// is included or linked to.
pub(super) fn render_inline_doc_reference(
    html: &mut LinkWriter<'_>,
    reference: DocRef<'_>,
    index: &ProjectIndex,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let DocRef {
        title,
        target,
        link,
        span,
        inventory,
        written_in,
    } = reference;
    if !link {
        let _ = write!(
            html,
            "<span class=\"xref std std-doc\">{}</span>",
            html_escape::encode_text(target)
        );
        return;
    }
    match resolve_doc(index, written_in, target, inventory) {
        DocResolution::Local(target_doc) => {
            write_doc_link(html, index, title, target_doc, doc_path);
        }
        DocResolution::External(hit) => {
            let display = title.unwrap_or_else(|| hit.target.display_text());
            write_external_link(html, &hit, doc_path, &html_escape::encode_text(display));
        }
        DocResolution::Unresolved(kind) => {
            html.write_broken_link("#", html_escape::encode_text(title.unwrap_or(target)));
            broken_links.push(BrokenLink {
                kind,
                target: target.to_string(),
                span,
            });
        }
    }
}

/// What a `:doc:` resolved to.
enum DocResolution<'a> {
    /// A document of this site, by its path.
    Local(&'a str),
    /// A document another site's inventory lists.
    External(ExternalHit<'a>),
    /// Nothing the reference may link to; why.
    Unresolved(BrokenLinkKind),
}

/// Resolves the document name `target`, written in the document `written_in`.
fn resolve_doc<'a>(
    index: &'a ProjectIndex,
    written_in: &str,
    target: &str,
    inventory: &InventorySelector,
) -> DocResolution<'a> {
    let local = inventory
        .allows_local()
        .then(|| resolve_document(index, written_in, target))
        .flatten();
    if let Some(target_doc) = local {
        return DocResolution::Local(target_doc);
    }
    let entry_types = InventoryEntryTypes::only(DOC_ENTRY_TYPE);
    if !inventory.is_any()
        && let Some(hit) = resolve_external(index, &entry_types, target, inventory)
    {
        return DocResolution::External(hit);
    }
    if let InventorySelector::Named(name) = inventory
        && let Some(target_doc) = document_of_module(index, name.as_str(), target)
    {
        return DocResolution::Local(target_doc);
    }
    // No prefix and no type to list makes a bare one leave this site.
    let listed = inventory.is_any().then(|| {
        let external = InventorySelector::ExternalOnly;
        resolve_external(index, &entry_types, target, &external)
    });
    let local = match listed.flatten() {
        Some(hit) => BrokenLinkKind::DocInInventory(hit.inventory.name.clone()),
        None => BrokenLinkKind::DocReference,
    };
    let missed = unless_path_fault(local, PathConstruct::Doc, index, written_in, target);
    let names_module = matches!(
        inventory,
        InventorySelector::Named(name) if is_module(index, name.as_str())
    );
    DocResolution::Unresolved(if inventory.is_any() || names_module {
        missed
    } else {
        unresolved_kind(index, &entry_types, target, inventory, missed)
    })
}

/// Whether the site has pages of the module `name`, and no inventory of that name,
/// which would then be the one meant.
fn is_module(index: &ProjectIndex, name: &str) -> bool {
    let mut inventories = index.external_inventories.iter();
    let own = index.site_module.name().map(rinx_ast::ModuleName::as_str);
    (own == Some(name) || index.has_module(name))
        && inventories.all(|inventory| inventory.name.as_str() != name)
}

/// The document `target` of the module `name`, if [`is_module`] says it is one.
fn document_of_module<'a>(index: &'a ProjectIndex, name: &str, target: &str) -> Option<&'a str> {
    if !is_module(index, name) {
        return None;
    }
    let from_root = format!("{name}:/{}", target.trim_start_matches('/'));
    resolve_document(index, "", &from_root)
}

/// Where the `:doc:` to `target`, written in the page at `doc_path`, leads —
/// `None` when [`render_inline_doc_reference`] would draw it broken.
pub(super) fn doc_target(
    index: &ProjectIndex,
    target: &str,
    inventory: &InventorySelector,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    match resolve_doc(index, doc_path, target, inventory) {
        DocResolution::Local(target_doc) => Some(document_reference_target(index, target_doc)),
        DocResolution::External(hit) => Some(ReferenceTarget::external(
            None,
            hit.inventory,
            hit.target,
            doc_path,
        )),
        DocResolution::Unresolved(_) => None,
    }
}

/// The document `target_doc` as a reference target, titled as a bare `:doc:`
/// shows it — shared with `:any:`.
pub(super) fn document_reference_target(index: &ProjectIndex, target_doc: &str) -> ReferenceTarget {
    ReferenceTarget::in_document(
        index.document_title(target_doc).unwrap_or(NO_TITLE),
        target_doc,
        None,
    )
}

/// Writes the link to `target_doc`, a document of this site, from the page at
/// `doc_path`: Sphinx's `reference internal` anchor around a `doc` span
/// showing `title`, else the document's own title, else `<no title>`.
///
/// Shared with `:any:`, so a document it finds is drawn exactly as `:doc:`
/// draws one.
pub(super) fn write_doc_link(
    html: &mut LinkWriter<'_>,
    index: &ProjectIndex,
    title: Option<&str>,
    target_doc: &str,
    doc_path: &str,
) {
    let href = relative_doc_href(target_doc, doc_path);
    html.write_link(
        format_args!(
            "class=\"reference internal\" href=\"{}\"",
            html_escape::encode_double_quoted_attribute(&href)
        ),
        doc_text(index, title, target_doc),
    );
}

/// What a link to `target_doc` shows, as [`write_doc_link`] says.
pub(super) fn doc_text(index: &ProjectIndex, title: Option<&str>, target_doc: &str) -> String {
    let text = title
        .or_else(|| index.document_title(target_doc))
        .unwrap_or(NO_TITLE);
    format!(
        "<span class=\"doc\">{}</span>",
        html_escape::encode_text(text)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use rinx_ast::InventoryName;

    /// A site holding a titled page, a titleless one and a page in a
    /// subdirectory, and linking into Python's documentation.
    fn index() -> ProjectIndex {
        let mut index = crate::test_support::index_linking_into_python();
        for doc in ["index.rst", "notes.rst", "guide/intro.rst"] {
            index.documents.insert(doc.to_string());
        }
        index
            .document_titles
            .insert("index.rst".to_string(), "Home & away".to_string());
        index
            .document_titles
            .insert("guide/intro.rst".to_string(), "Introduction".to_string());
        index
    }

    /// Renders `reference` from `doc_path`, returning the HTML and what broke.
    fn render_from(doc_path: &str, reference: DocRef<'_>) -> (String, Vec<BrokenLink>) {
        let mut html = String::new();
        let mut broken_links = Vec::new();
        let reference = DocRef {
            written_in: doc_path,
            ..reference
        };
        render_inline_doc_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            reference,
            &index(),
            doc_path,
            &mut broken_links,
        );
        (html, broken_links)
    }

    fn doc_ref<'a>(target: &'a str, inventory: &'a InventorySelector) -> DocRef<'a> {
        DocRef {
            title: None,
            target,
            link: true,
            span: None,
            inventory,
            written_in: "",
        }
    }

    #[test]
    fn test_resolve_doc_takes_the_name_of_a_module_for_an_inventory() {
        // Given
        let mut index = index();
        index
            .documents
            .insert("_external/extdocs/guide/a.rst".to_string());
        index.site_module = rinx_ast::ModuleName::new("maindocs").ok().into();
        let found = |name: &str, target: &str| {
            let selector = InventorySelector::Named(InventoryName::new(name).expect("a name"));
            match resolve_doc(&index, "guide/intro.rst", target, &selector) {
                DocResolution::Local(found) => Ok(found.to_string()),
                DocResolution::External(hit) => Ok(hit.href("")),
                DocResolution::Unresolved(kind) => Err(kind),
            }
        };

        // When / Then
        for (name, target, expected) in [
            ("extdocs", "guide/a", "_external/extdocs/guide/a.rst"),
            ("extdocs", "/guide/a", "_external/extdocs/guide/a.rst"),
            ("maindocs", "index", "index.rst"),
        ] {
            assert_eq!(found(name, target).as_deref(), Ok(expected), "{target}");
        }
        assert!(found("python", "tutorial/index").is_ok());
        assert_eq!(found("extdocs", "b"), Err(BrokenLinkKind::DocReference));
        assert!(matches!(
            found("nowhere", "b"),
            Err(BrokenLinkKind::UnknownInventory(_))
        ));
    }

    #[test]
    fn test_render_links_a_document_showing_its_title() {
        // Given / When
        let (html, broken) =
            render_from("index.rst", doc_ref("guide/intro", &InventorySelector::Any));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"guide/intro.html\">\
             <span class=\"doc\">Introduction</span></a>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_render_resolves_relative_to_the_referencing_document() {
        // Given / When
        let (up, _) = render_from(
            "guide/intro.rst",
            doc_ref("../notes", &InventorySelector::Any),
        );
        let (root, _) = render_from(
            "guide/intro.rst",
            doc_ref("/index", &InventorySelector::Any),
        );

        // Then
        assert!(up.contains("href=\"../notes.html\""), "{up}");
        assert!(root.contains("href=\"../index.html\""), "{root}");
        assert!(root.contains(">Home &amp; away<"), "{root}");
    }

    #[test]
    fn test_render_shows_no_title_for_a_titleless_document() {
        // Given / When
        let (html, broken) = render_from("index.rst", doc_ref("notes", &InventorySelector::Any));

        // Then
        assert!(
            html.contains("<span class=\"doc\">&lt;no title&gt;</span>"),
            "{html}"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_render_prefers_an_explicit_title() {
        // Given
        let reference = DocRef {
            title: Some("the notes"),
            ..doc_ref("notes", &InventorySelector::Any)
        };

        // When
        let (html, _) = render_from("index.rst", reference);

        // Then
        assert!(
            html.contains("<span class=\"doc\">the notes</span>"),
            "{html}"
        );
    }

    #[test]
    fn test_render_writes_an_unlinked_bang_form_as_text() {
        // Given
        let reference = DocRef {
            link: false,
            ..doc_ref("Notes <notes>", &InventorySelector::Any)
        };

        // When
        let (html, broken) = render_from("index.rst", reference);

        // Then
        assert_eq!(
            html,
            "<span class=\"xref std std-doc\">Notes &lt;notes&gt;</span>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_render_reports_an_unknown_document() {
        // Given
        let at = Span::new(
            rinx_ast::Position::new(4, 1),
            rinx_ast::Position::new(4, 16),
        );
        let reference = DocRef {
            span: Some(at),
            ..doc_ref("missing", &InventorySelector::Any)
        };

        // When
        let (html, broken) = render_from("index.rst", reference);

        // Then
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">missing</a>");
        assert_eq!(
            broken,
            vec![BrokenLink {
                kind: BrokenLinkKind::DocReference,
                target: "missing".to_string(),
                span: Some(at),
            }]
        );
    }

    #[test]
    fn test_render_searches_no_inventory_without_an_external_prefix() {
        // Given — Python's inventory lists `tutorial/index`, this site does not
        // When
        let (html, broken) = render_from(
            "index.rst",
            doc_ref("tutorial/index", &InventorySelector::Any),
        );

        // Then
        assert!(html.contains("broken-link"), "{html}");
        assert_eq!(broken.len(), 1);
    }

    #[test]
    fn test_listing_std_doc_lets_no_bare_doc_role_leave_the_site() {
        // Given
        let mut index = crate::test_support::index_linking_into_python();

        for listed in [&["std:doc"][..], &["std"], &[]] {
            index.unprefixed_types = crate::test_support::unprefixed_types(listed);

            // When
            let any = InventorySelector::Any;
            let found = resolve_doc(&index, "index.rst", "tutorial/index", &any);

            // Then
            let DocResolution::Unresolved(kind) = found else {
                panic!("{listed:?}");
            };
            assert!(
                matches!(kind, BrokenLinkKind::DocInInventory(_)),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn test_render_links_into_an_inventory_with_an_external_prefix() {
        // Given
        let named = InventorySelector::Named(InventoryName::new("python").unwrap());

        // When
        let (external, _) = render_from(
            "guide/intro.rst",
            doc_ref("tutorial/index", &InventorySelector::ExternalOnly),
        );
        let (by_name, _) = render_from("index.rst", doc_ref("tutorial/index", &named));

        // Then — the target is looked up as written, not made relative
        assert_eq!(
            external,
            "<a class=\"reference external\" \
             href=\"https://docs.python.org/3/tutorial/index.html\" \
             title=\"(in Python v3.12)\">The Python Tutorial</a>"
        );
        assert_eq!(by_name, external);
    }

    #[test]
    fn test_render_never_links_a_local_document_for_an_external_role() {
        // Given — `index` is a document of this site, and of no inventory
        // When
        let (html, broken) = render_from(
            "index.rst",
            doc_ref("index", &InventorySelector::ExternalOnly),
        );

        // Then
        assert!(html.contains("broken-link"), "{html}");
        assert_eq!(broken[0].kind, BrokenLinkKind::DocReference);
    }

    #[test]
    fn test_render_reports_an_undeclared_inventory_by_name() {
        // Given
        let nope = InventoryName::new("nope").unwrap();
        let selector = InventorySelector::Named(nope.clone());

        // When
        let (_, broken) = render_from("index.rst", doc_ref("tutorial/index", &selector));

        // Then
        assert_eq!(broken[0].kind, BrokenLinkKind::UnknownInventory(nope));
    }

    #[test]
    fn test_doc_text_is_the_text_given_or_the_documents_title() {
        // Given
        let index = index();

        // When / Then
        for (title, document, expected) in [
            (Some("a<b"), "index.rst", "a&lt;b"),
            (None, "index.rst", "Home &amp; away"),
            (None, "notes.rst", "&lt;no title&gt;"),
        ] {
            assert_eq!(
                doc_text(&index, title, document),
                format!("<span class=\"doc\">{expected}</span>")
            );
        }
    }
}
