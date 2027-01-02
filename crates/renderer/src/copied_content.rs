//! Showing content where it is not written: an entity update's justification,
//! which an entity's template shows on the page of the entity.
//!
//! The copy says what the original does. Its references lead where they lead
//! on the page of the document it is written in — another scope, another
//! directory, another namespace and other hyperlink targets than this page's. The rest is the
//! original's alone: a page holds an `id` once, the general index links the
//! original, and what is wrong with the content is reported where it can be
//! mended — on the page of its document, even when the site hides it there
//! ([`report_unshown`]).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use rinx_ast::{Directive, Node, NumberedEquation, equations_numbered_without_label};
use rinx_index::{DocumentHyperlinkTargets, EntityUpdateRecord};
use rinx_scope::DocumentScopes;

use crate::RenderCtx;
use crate::blocks::render_nodes;

/// The hyperlink targets a copy from another document finds by name: none, since the project index
/// keeps its references with the URIs they lead to.
static NO_TARGETS: LazyLock<DocumentHyperlinkTargets> =
    LazyLock::new(DocumentHyperlinkTargets::default);

/// What sets content being rendered apart from what the page shows as its own:
/// a copy, or content rendered for its errors only.
#[derive(Debug, Clone)]
pub(crate) struct CopiedContent<'a> {
    /// The document of the page the copy is on.
    page_source: &'a str,
    /// Whether the ids are left to the original. It carries none when the
    /// site hides it, and this page is its own.
    withholds_ids: bool,
    /// The positions in `ProjectIndex::entity_updates` of the updates whose
    /// justification is being shown, outermost first.
    updates: Vec<usize>,
    /// The equations of the content that have a number without a label, keyed
    /// by the address of the copied directive.
    unlabelled_equations: HashMap<*const Directive, &'a NumberedEquation>,
}

impl<'a> CopiedContent<'a> {
    /// Some content of another document, on the page of `page_source`.
    #[cfg(test)]
    pub(crate) fn on_page_of(page_source: &'a str) -> Self {
        Self {
            page_source,
            withholds_ids: true,
            updates: Vec::new(),
            unlabelled_equations: HashMap::new(),
        }
    }

    /// The document of the page the copy is on.
    pub(crate) fn page_source(&self) -> &'a str {
        self.page_source
    }

    /// Whether the content leaves its ids unwritten.
    pub(crate) fn withholds_ids(&self) -> bool {
        self.withholds_ids
    }

    /// The number and id that the original of `directive`, an equation of the
    /// content, has without a label.
    pub(crate) fn unlabelled_equation(
        &self,
        directive: &Directive,
    ) -> Option<&'a NumberedEquation> {
        self.unlabelled_equations
            .get(&std::ptr::from_ref(directive))
            .copied()
    }
}

/// What [`CopiedContent::unlabelled_equations`] holds for the body of `record`.
fn unlabelled_equations(
    record: &EntityUpdateRecord,
) -> HashMap<*const Directive, &NumberedEquation> {
    equations_numbered_without_label(&record.update.body)
        .into_iter()
        .map(std::ptr::from_ref)
        .zip(&record.unlabelled_equations)
        .collect()
}

/// Reports what is wrong with `nodes`, content of the page the site hides,
/// where it is written. The page gets nothing else of it: no HTML, no `id`,
/// no diagram to compile and no change to what follows.
pub(crate) fn report_unshown(nodes: &[Node], ctx: &mut RenderCtx<'_>) {
    let outer = ctx.copied.take();
    ctx.copied = Some(CopiedContent {
        page_source: outer
            .as_ref()
            .map_or(ctx.original_doc_path, CopiedContent::page_source),
        withholds_ids: true,
        // An entity in `nodes` may show one of them again.
        updates: outer
            .as_ref()
            .map_or_else(Vec::new, |copied| copied.updates.clone()),
        // No number is seen.
        unlabelled_equations: HashMap::new(),
    });
    let page_ids = std::mem::take(ctx.id_allocator);
    let page_diagrams = ctx.diagram_sources.len();
    let page_tab_sets = ctx.synced_tab_sets;
    // A template is missed where an entity is shown through it.
    let page_template_errors = ctx.entity_template_errors.len();

    keeping_page_settings(ctx, |ctx| render_nodes(&mut String::new(), nodes, ctx));

    ctx.entity_template_errors.truncate(page_template_errors);
    ctx.diagram_sources.truncate(page_diagrams);
    ctx.synced_tab_sets = page_tab_sets;
    *ctx.id_allocator = page_ids;
    ctx.copied = outer;
}

/// Runs `render`, and undoes what a `.. highlight::` or `.. contents::` in
/// the content it renders changes for the rest of the page.
fn keeping_page_settings<'a>(ctx: &mut RenderCtx<'a>, render: impl FnOnce(&mut RenderCtx<'a>)) {
    let backlinks = std::mem::take(ctx.contents_backlinks);
    let language = ctx.highlight_language.clone();
    let threshold = ctx.linenothreshold;
    let force = ctx.highlight_force;

    render(ctx);

    *ctx.contents_backlinks = backlinks;
    ctx.highlight_language = language;
    ctx.linenothreshold = threshold;
    ctx.highlight_force = force;
}

/// The justification of the update at `update_index` in the project index,
/// rendered to HTML — empty when the index holds none there, and for one
/// that is being shown already: an entity written in the justification of its
/// own update would show it without end.
pub(crate) fn render_justification(update_index: usize, ctx: &mut RenderCtx<'_>) -> String {
    let index = ctx.index;
    let Some(record) = index.entity_updates.get(update_index) else {
        return String::new();
    };
    let outer = ctx.copied.take();
    let mut updates = outer
        .as_ref()
        .map_or_else(Vec::new, |copied| copied.updates.clone());
    if updates.contains(&update_index) {
        ctx.copied = outer;
        return String::new();
    }
    updates.push(update_index);
    let page_source = outer
        .as_ref()
        .map_or(ctx.original_doc_path, CopiedContent::page_source);
    let copied = CopiedContent {
        page_source,
        withholds_ids: ctx.show_entity_updates.is_visible()
            || record.doc_path != page_source
            || outer.as_ref().is_some_and(CopiedContent::withholds_ids),
        updates,
        unlabelled_equations: unlabelled_equations(record),
    };

    let reported = Reported::so_far(ctx);
    let mut html = String::new();
    render_copy(&mut html, record, copied, ctx);
    ctx.copied = outer;
    reported.discard_later(ctx);
    html
}

/// Renders the body of `record` as `copied`, with the context its document
/// gives it, and puts the page's own back.
fn render_copy<'a>(
    html: &mut String,
    record: &'a EntityUpdateRecord,
    copied: CopiedContent<'a>,
    ctx: &mut RenderCtx<'a>,
) {
    let body = &record.update.body;
    let scopes = Rc::new(DocumentScopes::within(record.scope.clone(), body));

    ctx.copied = Some(copied);
    let page_doc_path = std::mem::replace(&mut ctx.original_doc_path, &record.doc_path);
    let page_scopes = std::mem::replace(&mut ctx.scopes, scopes);
    let page_targets = ctx.hyperlink_targets;
    let page_names = ctx.names;
    let page_resolvers = (ctx.domain_resolver.clone(), ctx.option_resolver.clone());
    if record.doc_path != page_doc_path {
        ctx.hyperlink_targets = &NO_TARGETS;
        ctx.names = ctx.index.names_seen_in(&record.doc_path);
        ctx.domain_resolver = page_resolvers.0.seen_from(ctx.names);
        ctx.option_resolver = page_resolvers.1.seen_from(ctx.names);
    }
    let page_links = std::mem::take(&mut ctx.anonymous_links);
    // The blocks' positions are the other document's, and the original is
    // what an editor scrolls to.
    let page_source_map = ctx.source_lines.take();

    keeping_page_settings(ctx, |ctx| render_nodes(html, body, ctx));

    ctx.original_doc_path = page_doc_path;
    ctx.scopes = page_scopes;
    ctx.hyperlink_targets = page_targets;
    ctx.names = page_names;
    (ctx.domain_resolver, ctx.option_resolver) = page_resolvers;
    ctx.anonymous_links = page_links;
    ctx.source_lines = page_source_map;
}

/// Declares [`Reported`] over the lists of errors a [`RenderCtx`] collects
/// about a document's content, each error with a `span`.
macro_rules! reported {
    ($($errors:ident),+ $(,)?) => {
        /// How many errors of each kind the page had when a copy was begun.
        struct Reported {
            $($errors: usize,)+
        }

        impl Reported {
            /// The errors reported up to now.
            fn so_far(ctx: &RenderCtx<'_>) -> Self {
                Self {
                    $($errors: ctx.$errors.len(),)+
                }
            }

            /// Drops every error reported since: the page of the original
            /// reports it, at its own place.
            fn discard_later(&self, ctx: &mut RenderCtx<'_>) {
                $(ctx.$errors.truncate(self.$errors);)+
            }
        }
    };
}

reported!(
    broken_links,
    object_type_mismatches,
    math_errors,
    empty_listing_errors,
    diagram_errors,
    highlight_errors,
    image_errors,
);

#[cfg(test)]
mod tests {
    use rinx_ast::{
        AdvisoryTitle, EntityUpdate, EntityUpdateSource, HyperlinkTarget, InlineNode,
        InventorySelector, LinkDestination, ObjectType, PyObjectType, ResolvedLanguage, TargetName,
        TargetSearchOrder, UpdateTarget,
    };
    use rinx_index::ProjectIndex;

    use super::*;
    use crate::EmbeddedAssets;
    use crate::blocks::EntityUpdateVisibility;
    use crate::blocks::render_test_support::with_ctx_for;
    use crate::resolution::OptionResolution;

    /// An index holding one update, written in `doc_path` with `body`.
    fn index_with(doc_path: &str, body: Vec<Node>) -> ProjectIndex {
        let mut update = EntityUpdate::new(
            EntityUpdateSource::EntityUpdate,
            UpdateTarget {
                candidate_id: None,
                filter: None,
                raw: "REQ_001".to_string(),
            },
        );
        update.body = body;
        let mut index = ProjectIndex::default();
        index.entity_updates.push(EntityUpdateRecord {
            doc_path: doc_path.to_string(),
            update,
            scope: rinx_scope::Scope::default(),
            captions_before: 0,
            unlabelled_equations: Vec::new(),
        });
        index
    }

    /// Runs `body` with the context of the page `reqs.rst` over `index`.
    fn on_page<R>(index: &ProjectIndex, body: impl FnOnce(&mut RenderCtx<'_>) -> R) -> R {
        with_ctx_for(
            index,
            "reqs.rst",
            ResolvedLanguage::default(),
            &EmbeddedAssets::new(),
            body,
        )
    }

    fn broken_reference() -> Node {
        Node::paragraph(vec![InlineNode::Reference {
            display: None,
            target: "nope".to_string(),
            link: true,
            span: Some(rinx_ast::Span::whole_line(9, "nope")),
            inventory: InventorySelector::Any,
        }])
    }

    #[test]
    fn test_render_justification_is_empty_without_an_update() {
        // Given
        let index = ProjectIndex::default();

        // When
        let html = on_page(&index, |ctx| render_justification(0, ctx));

        // Then
        assert_eq!(html, "");
    }

    #[test]
    fn test_render_justification_gives_the_page_its_context_back() {
        // Given
        let highlight = Node::directive(Directive::Highlight {
            language: ResolvedLanguage::None,
            linenothreshold: std::num::NonZeroU32::new(3),
            force: true,
        });
        let index = index_with("specs/updates.rst", vec![highlight]);

        on_page(&index, |ctx| {
            let language = ctx.highlight_language.clone();

            // When
            render_justification(0, ctx);

            // Then
            assert!(ctx.copied.is_none());
            assert_eq!(ctx.original_doc_path, "reqs.rst");
            assert_eq!(ctx.highlight_language, language);
            assert_eq!(ctx.linenothreshold, None);
            assert!(!ctx.highlight_force);
        });
    }

    #[test]
    fn test_render_justification_leads_a_markdown_link_from_the_page_it_is_written_on() {
        // Given
        let link = Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text("a".to_string())],
            target: HyperlinkTarget::Uri {
                uri: rinx_ast::LinkAddress::new("a.html").expect("an address"),
                title: AdvisoryTitle::new("A"),
                attributes: None,
            },
            span: None,
        }]);
        let index = index_with("specs/updates.md", vec![link]);

        // When
        let html = on_page(&index, |ctx| render_justification(0, ctx));

        // Then
        assert_eq!(html, "<p><a href=\"specs/a.html\" title=\"A\">a</a></p>\n");
    }

    #[test]
    fn test_render_justification_leads_a_fragment_to_the_page_it_is_written_on() {
        // Given
        let link = Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text("label".to_string())],
            target: HyperlinkTarget::embedded(LinkDestination::Uri("#label".to_string())),
            span: None,
        }]);

        for (written_in, href) in [
            ("specs/updates.rst", "specs/updates.html#label"),
            ("reqs.rst", "#label"),
        ] {
            let index = index_with(written_in, vec![link.clone()]);

            // When
            let html = on_page(&index, |ctx| render_justification(0, ctx));

            // Then
            assert!(html.contains(&format!("href=\"{href}\"")), "{html}");
        }
    }

    #[test]
    fn test_render_justification_finds_the_names_of_the_namespace_it_is_written_in() {
        // Given — a label of that namespace, which no page of another finds
        let reference = Node::paragraph(vec![InlineNode::Reference {
            display: None,
            target: "x".to_string(),
            link: true,
            span: None,
            inventory: rinx_ast::InventorySelector::Any,
        }]);
        let mut index = index_with("specs/updates.rst", vec![reference]);
        index.merge(crate::test_support::labels_in(
            &[],
            &[("b", "specs/updates.rst", "x")],
        ));

        // When
        let html = on_page(&index, |ctx| render_justification(0, ctx));

        // Then
        assert!(html.contains("href=\"specs/updates.html#x\""), "{html}");
    }

    #[test]
    fn test_render_justification_finds_objects_and_options_of_its_namespace() {
        // Given — the page, of no namespace, and that of the update have both
        let object = InlineNode::DomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            name: "f".to_string(),
            display: "f".to_string(),
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: InventorySelector::Any,
        };
        let option = InlineNode::OptionReference {
            display: "-x".to_string(),
            target: "-x".to_string(),
            link: true,
            span: None,
            inventory: InventorySelector::Any,
        };
        let references = Node::paragraph(vec![object, option]);
        let mut index = index_with("specs/updates.rst", vec![references]);
        index.merge(crate::test_support::names_in(
            &[],
            &[
                ("specs", "specs/updates.rst", "py:function", "f"),
                ("specs", "specs/updates.rst", "std:cmdoption", "-x"),
                ("", "reqs.rst", "py:function", "f"),
                ("", "reqs.rst", "std:cmdoption", "-x"),
            ],
        ));

        on_page(&index, |ctx| {
            // When
            let copy = render_justification(0, ctx);
            let any = InventorySelector::Any;
            let own = ctx.option_resolver.resolve(None, "-x", &any);

            // Then
            assert_eq!(copy.matches("specs/updates.html#").count(), 2, "{copy}");
            assert!(
                matches!(own, OptionResolution::Resolved { doc_path, .. } if doc_path == "reqs.rst"),
                "the page has its own resolvers back"
            );
        });
    }

    #[test]
    fn test_render_justification_does_not_link_a_target_of_the_page() {
        // Given — a name the document of the update leaves undefined
        let link = Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text("own".to_string())],
            target: HyperlinkTarget::Reference(TargetName::new("own")),
            span: None,
        }]);
        let index = index_with("specs/updates.rst", vec![link]);

        // When
        let html = on_page(&index, |ctx| render_justification(0, ctx));

        // Then
        assert!(html.contains("broken-link"), "{html}");
    }

    #[test]
    fn test_render_justification_leaves_its_errors_to_the_page_of_the_original() {
        for visibility in [EntityUpdateVisibility::Show, EntityUpdateVisibility::Hide] {
            for written_in in ["specs/updates.rst", "reqs.rst"] {
                // Given
                let index = index_with(written_in, vec![broken_reference()]);

                on_page(&index, |ctx| {
                    ctx.show_entity_updates = visibility;

                    // When
                    let html = render_justification(0, ctx);

                    // Then
                    assert!(html.contains("broken-link"), "{html}");
                    assert_eq!(*ctx.broken_links, [], "{visibility:?} {written_in}");
                });
            }
        }
    }

    #[test]
    fn test_a_copy_finds_the_number_of_its_equations_without_a_label() {
        // Given
        let equation = |is_numbered| {
            Node::directive(Directive::Math {
                parts: vec!["a".to_string()],
                label: None,
                name: None,
                nowrap: true,
                is_numbered,
                classes: Vec::new(),
                span: None,
            })
        };
        let body = vec![equation(false), equation(true)];
        let mut index = index_with("specs/updates.md", body);
        let record = &mut index.entity_updates[0];
        record.unlabelled_equations = vec![NumberedEquation {
            number: 3,
            id: "equation-1".to_string(),
        }];
        let record = &index.entity_updates[0];
        let copied = CopiedContent {
            unlabelled_equations: unlabelled_equations(record),
            ..CopiedContent::on_page_of("reqs.rst")
        };

        // When
        let numbers: Vec<_> = record
            .update
            .body
            .iter()
            .map(|node| match node {
                Node::Directive { directive, .. } => copied.unlabelled_equation(directive),
                _ => None,
            })
            .map(|equation| equation.map(|it| it.number))
            .collect();

        // Then
        assert_eq!(numbers, [None, Some(3)]);
    }

    #[test]
    fn test_report_unshown_reports_an_error_at_its_place() {
        // Given
        let index = ProjectIndex::default();

        on_page(&index, |ctx| {
            // When
            report_unshown(&[broken_reference()], ctx);

            // Then
            let lines: Vec<_> = ctx
                .broken_links
                .iter()
                .map(|link| link.span.map(|span| span.start.line))
                .collect();
            assert_eq!(lines, [Some(9)]);
        });
    }

    #[test]
    fn test_report_unshown_leaves_the_page_as_it_was() {
        // Given
        let source = "\
.. highlight:: c
   :force:

.. contents:: Own

.. uml::

   a -> b

.. markup-example::

   .. rst-example::

      a

   .. myst-example::

      a
";
        let nodes = rinx_parser::parse("reqs.rst", source, &rinx_parser::ParseCtx::default())
            .document
            .nodes;
        let index = ProjectIndex::default();

        on_page(&index, |ctx| {
            // When
            report_unshown(&nodes, ctx);

            // Then
            assert!(ctx.copied.is_none());
            assert_eq!(ctx.highlight_language, ResolvedLanguage::default());
            assert!(!ctx.highlight_force);
            assert!(ctx.diagram_sources.is_empty());
            assert_eq!(ctx.synced_tab_sets, 0);
            assert_eq!(ctx.id_allocator.allocate("own"), "own");
        });
    }

    #[test]
    fn test_keeping_page_settings_undoes_what_the_content_changes() {
        // Given
        let index = ProjectIndex::default();
        let section = rinx_ast::SectionId::from_title("Section");

        on_page(&index, |ctx| {
            ctx.contents_backlinks
                .insert(section.clone(), "#toc-entry-1".to_string());

            // When
            keeping_page_settings(ctx, |ctx| {
                ctx.contents_backlinks
                    .insert(section.clone(), "#other".to_string());
                ctx.highlight_language = ResolvedLanguage::None;
                ctx.linenothreshold = std::num::NonZeroU32::new(3);
                ctx.highlight_force = true;
            });

            // Then
            assert_eq!(ctx.contents_backlinks[&section], "#toc-entry-1");
            assert_eq!(ctx.highlight_language, ResolvedLanguage::default());
            assert_eq!(ctx.linenothreshold, None);
            assert!(!ctx.highlight_force);
        });
    }

    #[test]
    fn test_a_copy_claims_no_id_the_page_may_still_write() {
        // Given
        let index = ProjectIndex::default();
        on_page(&index, |ctx| {
            ctx.copied = Some(CopiedContent {
                page_source: "reqs.rst",
                withholds_ids: true,
                updates: vec![0],
                unlabelled_equations: HashMap::new(),
            });

            // When
            let in_the_copy = (
                ctx.claim_anchor_id("term-x"),
                ctx.index_anchor("index-0").is_some(),
                ctx.claim_target_id(Some(&TargetName::new("x"))).is_some(),
            );
            ctx.copied = None;

            // Then
            assert_eq!(in_the_copy, (false, false, false));
            assert!(ctx.claim_anchor_id("term-x"));
            assert_eq!(ctx.index_anchor("index-0"), Some("index-0"));
        });
    }

    #[test]
    fn test_a_relative_name_is_resolved_from_the_document_copied_from() {
        // Given
        let index = ProjectIndex::default();
        on_page(&index, |ctx| {
            assert_eq!(ctx.written_in(), "reqs.rst");
            assert_eq!(ctx.page_uri("near.html"), "near.html");
            let near = rinx_ast::LinkAddress::new("near.html").expect("an address");
            assert_eq!(ctx.page_address(&near), near);

            // When
            ctx.copied = Some(CopiedContent {
                page_source: "reqs.rst",
                withholds_ids: true,
                updates: vec![0],
                unlabelled_equations: HashMap::new(),
            });
            ctx.original_doc_path = "specs/updates.rst";

            // Then
            assert_eq!(ctx.written_in(), "specs/updates.rst");
            assert_eq!(ctx.page_uri("near.html"), "specs/near.html");
            assert_eq!(ctx.page_address(&near).as_str(), "specs/near.html");
        });
    }
}
