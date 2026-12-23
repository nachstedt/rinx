//! Showing content where it is not written: an entity update's justification,
//! which an entity's template shows on the page of the entity.
//!
//! The copy says what the original does. Its references lead where they lead
//! on the page of the document it is written in — another scope, another
//! directory and other hyperlink targets than this page's. The rest is the
//! original's alone: a page holds an `id` once, the general index links the
//! original, and what is wrong with the content is reported where it can be
//! mended.

use std::rc::Rc;
use std::sync::LazyLock;

use rinx_index::{DocumentHyperlinkTargets, EntityUpdateRecord};
use rinx_scope::DocumentScopes;

use crate::RenderCtx;
use crate::blocks::render_nodes;

/// The hyperlink targets a copy from another document finds by name: none, since the project index
/// keeps its references with the URIs they lead to.
static NO_TARGETS: LazyLock<DocumentHyperlinkTargets> =
    LazyLock::new(DocumentHyperlinkTargets::default);

/// What sets the copy being rendered apart from the page's own content.
#[derive(Debug, Clone)]
pub(crate) struct CopiedContent<'a> {
    /// The document of the page the copy is on.
    page_source: &'a str,
    /// Whether the original is what carries the ids and reports the errors.
    /// It does not when the site hides it, and this page is its own.
    withholds_ids: bool,
    /// The positions in `ProjectIndex::entity_updates` of the updates whose
    /// justification is being shown, outermost first.
    updates: Vec<usize>,
}

impl<'a> CopiedContent<'a> {
    /// The document of the page the copy is on.
    pub(crate) fn page_source(&self) -> &'a str {
        self.page_source
    }

    /// Whether the copy leaves its ids to the original.
    pub(crate) fn withholds_ids(&self) -> bool {
        self.withholds_ids
    }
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
    let is_shown_in_place = ctx.show_entity_updates.is_visible();
    let is_from_page = record.doc_path == page_source;
    let copied = CopiedContent {
        page_source,
        withholds_ids: is_shown_in_place
            || !is_from_page
            || outer.as_ref().is_some_and(CopiedContent::withholds_ids),
        updates,
    };

    let reported = Reported::so_far(ctx);
    let mut html = String::new();
    render_copy(&mut html, record, copied, ctx);
    ctx.copied = outer;
    if is_shown_in_place {
        reported.discard_later(ctx);
    } else if !is_from_page {
        reported.unplace_later(ctx);
    }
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
    if record.doc_path != page_doc_path {
        ctx.hyperlink_targets = &NO_TARGETS;
    }
    let page_links = std::mem::take(&mut ctx.anonymous_links);
    // The blocks' positions are the other document's, and the original is
    // what an editor scrolls to.
    let page_source_map = ctx.source_lines.take();
    // A `.. highlight::` or `.. contents::` in the copy is not the page's.
    let page_backlinks = std::mem::take(ctx.contents_backlinks);
    let page_language = ctx.highlight_language.clone();
    let page_threshold = ctx.linenothreshold;
    let page_force = ctx.highlight_force;

    render_nodes(html, body, ctx);

    ctx.original_doc_path = page_doc_path;
    ctx.scopes = page_scopes;
    ctx.hyperlink_targets = page_targets;
    ctx.anonymous_links = page_links;
    ctx.source_lines = page_source_map;
    *ctx.contents_backlinks = page_backlinks;
    ctx.highlight_language = page_language;
    ctx.linenothreshold = page_threshold;
    ctx.highlight_force = page_force;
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

            /// Drops every error reported since: the original reports it, at
            /// its own place.
            fn discard_later(&self, ctx: &mut RenderCtx<'_>) {
                $(ctx.$errors.truncate(self.$errors);)+
            }

            /// Takes the position from every error reported since: it counts
            /// lines in a file that is not this page's.
            fn unplace_later(&self, ctx: &mut RenderCtx<'_>) {
                $(for error in &mut ctx.$errors[self.$errors..] {
                    error.span = None;
                })+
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
        Directive, EntityUpdate, EntityUpdateSource, HyperlinkTarget, InlineNode,
        InventorySelector, LinkDestination, Node, ResolvedLanguage, TargetName, UpdateTarget,
    };
    use rinx_index::ProjectIndex;

    use super::*;
    use crate::EmbeddedAssets;
    use crate::blocks::EntityUpdateVisibility;
    use crate::blocks::render_test_support::with_ctx_for;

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
    fn test_render_justification_leads_a_fragment_to_the_page_it_is_written_on() {
        // Given
        let link = Node::paragraph(vec![InlineNode::Hyperlink {
            text: "label".to_string(),
            target: HyperlinkTarget::Embedded(LinkDestination::Uri("#label".to_string())),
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
    fn test_render_justification_does_not_link_a_target_of_the_page() {
        // Given — a name the document of the update leaves undefined
        let link = Node::paragraph(vec![InlineNode::Hyperlink {
            text: "own".to_string(),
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
    fn test_render_justification_reports_only_what_the_original_does_not() {
        for (visibility, written_in, reported) in [
            (EntityUpdateVisibility::Show, "specs/updates.rst", None),
            (EntityUpdateVisibility::Show, "reqs.rst", None),
            (
                EntityUpdateVisibility::Hide,
                "specs/updates.rst",
                Some(false),
            ),
            (EntityUpdateVisibility::Hide, "reqs.rst", Some(true)),
        ] {
            // Given
            let index = index_with(written_in, vec![broken_reference()]);

            on_page(&index, |ctx| {
                ctx.show_entity_updates = visibility;

                // When
                render_justification(0, ctx);

                // Then — as whether the error keeps its position
                let positions: Vec<bool> = ctx
                    .broken_links
                    .iter()
                    .map(|link| link.span.is_some())
                    .collect();
                assert_eq!(positions, Vec::from_iter(reported), "{written_in}");
            });
        }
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

            // When
            ctx.copied = Some(CopiedContent {
                page_source: "reqs.rst",
                withholds_ids: true,
                updates: vec![0],
            });
            ctx.original_doc_path = "specs/updates.rst";

            // Then
            assert_eq!(ctx.written_in(), "specs/updates.rst");
            assert_eq!(ctx.page_uri("near.html"), "specs/near.html");
        });
    }
}
