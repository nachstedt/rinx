//! `:any:` cross-reference rendering.
//!
//! The search is [`crate::resolution::AnyResolver`]'s; what is decided here is
//! what its outcome looks like. A single hit is drawn exactly as the role that
//! names that kind of target would draw it — through the same href builders —
//! with an extra `any` class where that role's markup has a class list, as
//! Sphinx adds one.

use rinx_ast::{InventorySelector, SourceFormat, Span};
use rinx_index::{NamesView, relative_doc_href};
use rinx_scope::Scope;

use super::doc_reference::{doc_text, document_reference_target, write_doc_link};
use super::domain_object_reference::{
    domain_object_href, domain_object_reference_target, module_title_attribute,
};
use super::external_link::write_external_link;
use super::math::{equation_href, equation_number, equation_reference_target, write_equation_link};
use super::reference::{
    label_link_text, label_reference_target, special_page_target, write_special_page_link,
};
use super::term_reference::{term_href, term_reference_target};
use crate::link::LinkWriter;
use crate::resolution::{
    AnyHit, AnyResolution, AnyResolver, ExternalHit, WrittenAt, label_href, unless_path_fault,
    without_prefix,
};
use crate::{BrokenLink, BrokenLinkKind, PathConstruct, ReferenceTarget};

/// An `:any:` as the author wrote it.
#[derive(Debug, Clone, Copy)]
pub(super) struct AnyRef<'a> {
    /// The explicit title of the `Title <target>` form, if one was written.
    pub title: Option<&'a str>,
    /// The name to search every kind of target for.
    pub target: &'a str,
    /// `false` for the `!` form, which is never looked up.
    pub link: bool,
    /// Where the role was written, when the parser could place it.
    pub span: Option<Span>,
    /// Which sites may define the target — see [`InventorySelector`].
    pub inventory: &'a InventorySelector,
    /// The document the role is written in, which a relative name is resolved
    /// from — another one than the page's in copied content.
    pub written_in: &'a str,
    /// The markup the role is written in, which a suggested one is spelled in.
    pub format: SourceFormat,
}

/// Renders an `:any:` cross-reference written inside `scope`.
///
/// Exactly one hit links; none, or several, draws the broken-link fallback
/// and reports why. Several is reported rather than resolved to the first, as
/// Sphinx does: which hit comes first is an accident of search order the
/// reader cannot see.
pub(super) fn render_inline_any_reference(
    html: &mut LinkWriter<'_>,
    reference: AnyRef<'_>,
    resolver: &AnyResolver<'_, '_>,
    scope: &Scope,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let AnyRef {
        title,
        target,
        link,
        span,
        inventory,
        written_in,
        format,
    } = reference;
    let literal = any_literal(title.unwrap_or(target));
    if !link {
        html.push_str(&literal);
        return;
    }
    let mut report = |html: &mut LinkWriter<'_>, kind| {
        html.write_broken_link("#", &literal);
        broken_links.push(BrokenLink {
            kind,
            target: target.to_string(),
            span,
        });
    };
    let at = WrittenAt {
        scope,
        program: scope.program.current(),
        doc_path: written_in,
    };
    match resolver.resolve(at, target, inventory) {
        AnyResolution::Local { hits, prefix } => {
            let target = without_prefix(target, target, prefix);
            if let [hit] = &hits[..] {
                write_hit(html, hit, title, target, resolver.names, doc_path);
            } else {
                report(
                    html,
                    BrokenLinkKind::AmbiguousAnyReference {
                        candidates: hits
                            .iter()
                            .map(|hit| hit.disambiguating_role(target, resolver.names, format))
                            .collect(),
                    },
                );
            }
        }
        AnyResolution::External(hit) => {
            write_external_link(html, &hit, doc_path, &external_text(&hit, title));
        }
        AnyResolution::Contested(documents) => {
            report(html, BrokenLinkKind::AmbiguousTarget { documents });
        }
        AnyResolution::NotFound => report(
            html,
            resolver.unresolved_kind(
                at,
                target,
                inventory,
                unless_path_fault(
                    BrokenLinkKind::AnyReference,
                    PathConstruct::Any,
                    resolver.names.index(),
                    written_in,
                    target,
                ),
                format,
            ),
        ),
    }
}

/// Where `reference`, written inside `scope` in the page at `doc_path`,
/// leads — `None` for the `!` form and whenever
/// [`render_inline_any_reference`] would draw it broken, ambiguity included.
pub(super) fn any_target(
    reference: AnyRef<'_>,
    resolver: &AnyResolver<'_, '_>,
    scope: &Scope,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    if !reference.link {
        return None;
    }
    let at = WrittenAt {
        scope,
        program: scope.program.current(),
        doc_path: reference.written_in,
    };
    let target = reference.target;
    match resolver.resolve(at, target, reference.inventory) {
        AnyResolution::Local { hits, prefix } => match &hits[..] {
            [hit] => {
                let target = without_prefix(target, target, prefix);
                Some(hit_target(hit, target, resolver.names))
            }
            _ => None,
        },
        AnyResolution::External(hit) => Some(ReferenceTarget::external(
            None,
            hit.inventory,
            hit.target,
            doc_path,
        )),
        AnyResolution::Contested(_) | AnyResolution::NotFound => None,
    }
}

/// The one target an `:any:` resolved to — each kind as its own role
/// describes it.
pub(super) fn hit_target(hit: &AnyHit<'_>, target: &str, names: NamesView<'_>) -> ReferenceTarget {
    match hit {
        AnyHit::Label(label) => label_reference_target(*label, target),
        AnyHit::Term { name, location } => term_reference_target(name, location),
        AnyHit::Option {
            name,
            doc_path: target_doc,
        } => domain_object_reference_target(
            rinx_ast::ObjectType::Std(rinx_ast::StdObjectType::Cmdoption),
            &name.qualified(),
            target_doc,
        ),
        AnyHit::Document {
            doc_path: target_doc,
        } => document_reference_target(names.index(), target_doc),
        AnyHit::Equation { label, location } => equation_reference_target(label, location),
        AnyHit::SpecialPage { page } => special_page_target(*page),
        AnyHit::DomainObject {
            object_type,
            qualified_name,
            doc_path: target_doc,
        } => domain_object_reference_target(*object_type, qualified_name, target_doc),
    }
}

/// What a link to `hit` shows: `title`, or else what the inventory calls it.
///
/// An inventory gives a title only to what has one — a label or a document —
/// and those Sphinx shows as text, not code.
pub(super) fn external_text(hit: &ExternalHit<'_>, title: Option<&str>) -> String {
    let shown = title.unwrap_or_else(|| hit.target.display_text());
    if hit.target.display_name.is_some() {
        format!(
            "<span class=\"xref any\">{}</span>",
            html_escape::encode_text(shown)
        )
    } else {
        any_literal(shown)
    }
}

/// The literal an `:any:` that found no single target shows, as Sphinx
/// shows it.
fn any_literal(text: &str) -> String {
    format!(
        "<code class=\"xref any docutils literal\">{}</code>",
        html_escape::encode_text(text)
    )
}

/// The href a page at `doc_path` links `hit` by — each kind's own role's.
pub(super) fn hit_href(hit: &AnyHit<'_>, doc_path: &str) -> String {
    match hit {
        AnyHit::Label(label) => label_href(*label, doc_path),
        AnyHit::Term { location, .. } => term_href(location, doc_path),
        AnyHit::Option {
            name,
            doc_path: target_doc,
        } => domain_object_href(
            rinx_ast::ObjectType::Std(rinx_ast::StdObjectType::Cmdoption),
            &name.qualified(),
            target_doc,
            doc_path,
        ),
        AnyHit::Document {
            doc_path: target_doc,
        } => relative_doc_href(target_doc, doc_path),
        AnyHit::Equation { location, .. } => equation_href(location, doc_path),
        AnyHit::SpecialPage { page } => crate::css_relative_path(doc_path, page.path),
        AnyHit::DomainObject {
            object_type,
            qualified_name,
            doc_path: target_doc,
        } => domain_object_href(*object_type, qualified_name, target_doc, doc_path),
    }
}

/// What a link to `hit` without a text of its own shows, `written` being what
/// the author named it by.
pub(super) fn hit_text(hit: &AnyHit<'_>, names: NamesView<'_>, written: &str) -> String {
    match hit {
        AnyHit::Label(label) => marked_as(hit, label_link_text(*label, None, written)),
        AnyHit::Equation { location, .. } => equation_number(location),
        AnyHit::SpecialPage { page } => marked_as(hit, page.title),
        AnyHit::Document { doc_path } => doc_text(names.index(), None, doc_path),
        AnyHit::Term { .. } | AnyHit::Option { .. } | AnyHit::DomainObject { .. } => {
            marked_as(hit, written)
        }
    }
}

/// `text` as the text of a link to `hit`, marked up as Sphinx does for that
/// kind of target.
fn marked_as(hit: &AnyHit<'_>, text: &str) -> String {
    let text = html_escape::encode_text(text);
    match hit {
        AnyHit::Label(_)
        | AnyHit::SpecialPage { .. }
        | AnyHit::Equation { .. }
        | AnyHit::Document { .. } => text.into_owned(),
        AnyHit::Term { .. } => format!("<span class=\"xref any std std-term\">{text}</span>"),
        AnyHit::Option { .. } => {
            format!("<code class=\"xref any std cmdoption docutils literal\">{text}</code>")
        }
        AnyHit::DomainObject { object_type, .. } => format!(
            "<code class=\"xref any {} {} docutils literal\">{text}</code>",
            object_type.domain().as_str(),
            object_type.as_str(),
        ),
    }
}

/// Writes the link to the one target an `:any:` resolved to.
fn write_hit(
    html: &mut LinkWriter<'_>,
    hit: &AnyHit<'_>,
    title: Option<&str>,
    target: &str,
    names: NamesView<'_>,
    doc_path: &str,
) {
    let inner = match hit {
        // An equation shows its number whatever was written, as `:eq:` does.
        AnyHit::Equation { location, .. } => {
            write_equation_link(html, location, doc_path);
            return;
        }
        // Drawn whole by `:ref:`'s own writer, as the label it is.
        AnyHit::SpecialPage { page } => {
            write_special_page_link(html, *page, title, doc_path);
            return;
        }
        // Drawn whole by `:doc:`'s own writer, `<no title>` included.
        AnyHit::Document {
            doc_path: target_doc,
        } => {
            write_doc_link(html, names.index(), title, target_doc, doc_path);
            return;
        }
        AnyHit::Label(_)
        | AnyHit::Term { .. }
        | AnyHit::Option { .. }
        | AnyHit::DomainObject { .. } => title.map_or_else(
            || hit_text(hit, names, target),
            |title| marked_as(hit, title),
        ),
    };
    let href = hit_href(hit, doc_path);
    let href_attr = html_escape::encode_double_quoted_attribute(&href);
    let title_attr = match hit {
        AnyHit::DomainObject {
            object_type,
            qualified_name,
            doc_path,
        } => module_title_attribute(names.index(), *object_type, qualified_name, doc_path),
        _ => String::new(),
    };
    html.write_link(
        format_args!("class=\"reference internal\" href=\"{href_attr}\"{title_attr}"),
        inner,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use crate::resolution::DomainObjectResolver;
    use crate::test_support::{define_label, names_mut, own_label, seen};
    use rinx_ast::{CObjectType, ObjectName, ObjectType, PyObjectType, TargetName, TermName};
    use rinx_index::ProjectIndex;
    use rinx_index::{EquationLocation, TermLocation};

    /// Renders `` :any:`written` `` from `index.rst`, returning the HTML and
    /// what was reported.
    fn render(
        index: &ProjectIndex,
        scope: &Scope,
        written: AnyRef<'_>,
    ) -> (String, Vec<BrokenLink>) {
        let domains = DomainObjectResolver::new(seen(index));
        let mut html = String::new();
        let mut broken_links = Vec::new();
        render_inline_any_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            written,
            &AnyResolver {
                names: seen(index),
                domains: &domains,
            },
            scope,
            "index.rst",
            &mut broken_links,
        );
        (html, broken_links)
    }

    fn bare(target: &str) -> AnyRef<'_> {
        AnyRef {
            title: None,
            target,
            link: true,
            span: None,
            inventory: &InventorySelector::Any,
            written_in: "index.rst",
            format: SourceFormat::Rst,
        }
    }

    #[test]
    fn test_a_label_hit_shows_its_section_title() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "guide.rst".to_string());
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("install"), "Installing".to_string());

        // When
        let (html, broken) = render(&index, &Scope::default(), bare("install"));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"guide.html#install\">Installing</a>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_a_python_object_hit_is_drawn_as_its_role_would_with_an_any_class() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "pkg.run",
            "api.rst",
        );
        let mut scope = Scope::default();
        scope.python.set_module("pkg");

        // When
        let (html, _) = render(&index, &scope, bare("run()"));

        // Then — the parens stay in the text, as the author wrote them
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"api.html#py:function:pkg.run\">\
             <code class=\"xref any py function docutils literal\">run()</code></a>"
        );
    }

    #[test]
    fn test_a_module_hit_carries_the_modules_tooltip_as_mod_does() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Module),
            "abc",
            "abc.rst",
        );
        names_mut(&mut index).modules.insert(
            ObjectName::new("abc"),
            rinx_index::ModuleEntry {
                synopsis: Some("Abstract base classes.".to_string()),
                ..rinx_index::ModuleEntry::new("abc.rst")
            },
        );

        // When
        let (html, _) = render(&index, &Scope::default(), bare("abc"));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"abc.html#py:module:abc\" \
             title=\"abc: Abstract base classes.\">\
             <code class=\"xref any py module docutils literal\">abc</code></a>"
        );
    }

    #[test]
    fn test_a_special_page_hit_links_the_page_as_ref_does() {
        // Given
        let index = ProjectIndex::default();

        // When
        let (html, broken) = render(&index, &Scope::default(), bare("genindex"));

        // Then
        assert_eq!(html, "<a href=\"genindex.html\">Index</a>");
        assert!(broken.is_empty());
    }

    #[test]
    fn test_a_term_hit_links_the_glossary_entry() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("Widget"),
            TermLocation::new("glossary.rst", "term-Widget"),
        );

        // When
        let (html, _) = render(&index, &Scope::default(), bare("widget"));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"glossary.html#term-Widget\">\
             <span class=\"xref any std std-term\">widget</span></a>"
        );
    }

    #[test]
    fn test_a_document_hit_shows_the_document_title() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("guide.rst".to_string(), "The guide".to_string());

        // When
        let (html, _) = render(&index, &Scope::default(), bare("guide"));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"guide.html\">\
             <span class=\"doc\">The guide</span></a>"
        );
    }

    #[test]
    fn test_a_titleless_document_hit_shows_no_title_as_doc_does() {
        // Given
        let mut index = ProjectIndex::default();
        index.documents.insert("notes.rst".to_string());

        // When
        let (html, broken) = render(&index, &Scope::default(), bare("notes"));

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"notes.html\">\
             <span class=\"doc\">&lt;no title&gt;</span></a>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_an_equation_hit_shows_its_number_whatever_the_title() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).equations.insert(
            TargetName::new("euler"),
            EquationLocation::new("math.rst", 2, "equation-euler"),
        );
        let written = AnyRef {
            title: Some("Euler"),
            ..bare("euler")
        };

        // When
        let (html, _) = render(&index, &Scope::default(), written);

        // Then
        assert!(html.contains("<span class=\"eqno\">(2)</span>"), "{html}");
        assert!(html.contains("href=\"math.html#equation-euler\""), "{html}");
    }

    #[test]
    fn test_an_option_hit_uses_the_ambient_program() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(rinx_ast::StdObjectType::Cmdoption),
            "prog.--verbose",
            "cli.rst",
        );
        let mut scope = Scope::default();
        scope.program.set("prog");

        // When
        let (html, broken) = render(&index, &scope, bare("--verbose"));

        // Then
        assert!(
            html.contains(
                "<code class=\"xref any std cmdoption docutils literal\">--verbose</code>"
            ),
            "{html}"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_an_explicit_title_replaces_the_target_text() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "MY_MACRO",
            "c.rst",
        );
        let written = AnyRef {
            title: Some("the macro"),
            ..bare("MY_MACRO")
        };

        // When
        let (html, _) = render(&index, &Scope::default(), written);

        // Then
        assert!(
            html.contains("<code class=\"xref any c macro docutils literal\">the macro</code>"),
            "{html}"
        );
    }

    #[test]
    fn test_a_suppressed_reference_is_a_literal_that_looks_nothing_up() {
        // Given — nothing at all is indexed
        let written = AnyRef {
            link: false,
            ..bare("pkg.run")
        };

        // When
        let (html, broken) = render(&ProjectIndex::default(), &Scope::default(), written);

        // Then
        assert_eq!(
            html,
            "<code class=\"xref any docutils literal\">pkg.run</code>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_an_ambiguous_reference_links_nothing_and_names_every_candidate() {
        // Given — a label and a Python function both called `shared`
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("shared"), "other.rst".to_string());
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "shared",
            "api.rst",
        );

        // When
        let (html, broken) = render(&index, &Scope::default(), bare("shared"));

        // Then
        assert_eq!(
            html,
            "<a href=\"#\" class=\"broken-link\">\
             <code class=\"xref any docutils literal\">shared</code></a>"
        );
        assert_eq!(
            broken,
            vec![BrokenLink {
                kind: BrokenLinkKind::AmbiguousAnyReference {
                    candidates: vec![
                        ":std:ref:`shared`".to_string(),
                        ":py:func:`shared`".to_string(),
                    ],
                },
                target: "shared".to_string(),
                span: None,
            }]
        );
    }

    #[test]
    fn test_an_unknown_target_is_reported_broken() {
        // Given / When
        let (html, broken) = render(&ProjectIndex::default(), &Scope::default(), bare("nothing"));

        // Then
        assert!(html.contains("class=\"broken-link\""), "{html}");
        assert_eq!(broken[0].kind, BrokenLinkKind::AnyReference);
        assert_eq!(broken[0].target, "nothing");
    }

    #[test]
    fn test_an_external_object_hit_is_drawn_as_a_literal_link_into_the_other_site() {
        // Given — nothing here is called `dict`, but Python's inventory is
        let index = crate::test_support::index_linking_into_python();

        // When
        let (html, broken) = render(&index, &Scope::default(), bare("dict"));

        // Then
        assert!(
            html.starts_with("<a class=\"reference external\""),
            "{html}"
        );
        assert!(
            html.contains("<code class=\"xref any docutils literal\">dict</code>"),
            "{html}"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_hit_text_is_what_the_role_of_its_kind_shows() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("a.rst".to_string(), "A <b>".to_string());
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("titled"), "T <b>".to_string());
        for name in ["titled", "bare"] {
            define_label(&mut index, name, "a.rst");
        }
        let label = |name| AnyHit::Label(own_label(&index, name));
        let equation = EquationLocation::new("a.rst", 2, "equation-x".to_string());
        let function = AnyHit::DomainObject {
            object_type: ObjectType::Py(PyObjectType::Function),
            qualified_name: "m.f".to_string(),
            doc_path: "a.rst",
        };
        let document = AnyHit::Document { doc_path: "a.rst" };
        let numbered = AnyHit::Equation {
            label: TargetName::new("x"),
            location: &equation,
        };

        // When / Then
        for (hit, expected) in [
            (label("titled"), "T &lt;b&gt;"),
            (label("bare"), "&lt;x"),
            (numbered, "<span class=\"eqno\">(2)</span>"),
            (document, "<span class=\"doc\">A &lt;b&gt;</span>"),
            (
                function,
                "<code class=\"xref any py function docutils literal\">&lt;x</code>",
            ),
        ] {
            assert_eq!(hit_text(&hit, seen(&index), "<x"), expected);
        }
    }

    #[test]
    fn test_marked_as_draws_each_kind_as_sphinx_does() {
        // Given
        let program = AnyHit::DomainObject {
            object_type: ObjectType::C(CObjectType::Function),
            qualified_name: "f".to_string(),
            doc_path: "a.rst",
        };
        let mut index = ProjectIndex::default();
        define_label(&mut index, "a", "a.rst");
        let label = AnyHit::Label(own_label(&index, "a"));

        // When / Then
        assert_eq!(
            marked_as(&program, "a & b"),
            "<code class=\"xref any c function docutils literal\">a &amp; b</code>"
        );
        assert_eq!(marked_as(&label, "a & b"), "a &amp; b");
    }

    #[test]
    fn test_external_text_is_code_unless_the_inventory_has_a_title() {
        // Given
        let index = crate::test_support::index_linking_into_python();
        let inventory = &index.external_inventories[0];
        let hit = |name: &str| {
            let filter = rinx_ast::InventoryFilter::new("", name);
            let (_, target) = inventory
                .matches(&filter.matcher())
                .next()
                .expect("a listing");
            ExternalHit::new(inventory, target)
        };

        // When / Then
        assert_eq!(
            external_text(&hit("dict"), None),
            "<code class=\"xref any docutils literal\">dict</code>"
        );
        assert_eq!(
            external_text(&hit("tut-intro"), None),
            "<span class=\"xref any\">An Informal Introduction to Python</span>"
        );
        assert_eq!(
            external_text(&hit("tut-intro"), Some("a<b")),
            "<span class=\"xref any\">a&lt;b</span>"
        );
    }
}
