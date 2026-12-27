//! Entity role (`:req:`, `:need:`, `:entity:`) reference rendering.

use super::RefText;
use rinx_ast::InlineNode;
use rinx_index::EntityRecord;

use crate::link::LinkWriter;
use crate::resolution::{EntityResolution, EntityResolver};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget, RenderCtx};

/// [`render_inline_entity_reference`] for `inline`, an
/// [`InlineNode::EntityReference`], with everything it needs from `ctx`.
pub(super) fn render_entity_reference_node(
    html: &mut String,
    inline: &InlineNode,
    ctx: &mut RenderCtx<'_>,
) {
    let InlineNode::EntityReference {
        role,
        target,
        display,
        link,
        span,
    } = inline
    else {
        unreachable!("render_indexed_cross_reference routes only entity roles here")
    };
    render_inline_entity_reference(
        &mut ctx.links.writer(html),
        role,
        RefText {
            display,
            target,
            link: *link,
            span: *span,
        },
        ctx.entity_resolver,
        ctx.doc_path,
        ctx.broken_links,
    );
}

/// Renders an entity reference, linking to the entity's anchor in its document.
///
/// A type mismatch still links: the target exists, and the reader is better
/// served by reaching it than by a dead link. What the mismatch buys is the
/// diagnostic — which is the whole reason a project declares typed roles
/// rather than relying on `:ref:`.
fn render_inline_entity_reference(
    html: &mut LinkWriter<'_>,
    role: &str,
    reference: RefText<'_>,
    resolver: &EntityResolver<'_>,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let RefText {
        display,
        target,
        link,
        span,
    } = reference;
    let unresolved_text = || {
        format!(
            "<span class=\"xref entity\">{}</span>",
            html_escape::encode_text(display)
        )
    };
    if !link {
        html.push_str(&unresolved_text());
        return;
    }

    let resolution = resolver.resolve(role, target);
    let record = match resolution {
        EntityResolution::Resolved(record) => record,
        EntityResolution::TypeMismatch(record) => {
            broken_links.push(BrokenLink {
                kind: BrokenLinkKind::EntityTypeMismatch {
                    role: role.to_string(),
                    found_type: record.type_name.clone(),
                },
                target: target.to_string(),
                span,
            });
            record
        }
        unresolved @ (EntityResolution::NotFound | EntityResolution::Contested(_)) => {
            html.write_broken_link("#", unresolved_text());
            let kind = match unresolved {
                EntityResolution::Contested(documents) => {
                    BrokenLinkKind::AmbiguousTarget { documents }
                }
                _ => BrokenLinkKind::EntityReference(role.to_string()),
            };
            broken_links.push(BrokenLink {
                kind,
                target: target.to_string(),
                span,
            });
            return;
        }
    };

    // A reference written with no explicit title shows the entity's own title
    // when it has one, so `:req:`REQ_001`` reads as prose rather than as an
    // identifier. An explicit title always wins.
    let id = entity_id_of(target);
    let shown = if display == target {
        record.display_text(&id)
    } else {
        display
    };
    let href = entity_href(record, doc_path, target);
    html.write_link(
        format_args!(
            "class=\"reference internal\" href=\"{}\"",
            html_escape::encode_double_quoted_attribute(&href)
        ),
        format_args!(
            "<span class=\"xref entity entity-{}\">{}</span>",
            html_escape::encode_double_quoted_attribute(&record.type_name),
            html_escape::encode_text(shown)
        ),
    );
}

/// Where the entity reference to `target`, written with `role`, leads —
/// `None` whenever [`render_inline_entity_reference`] would draw it broken. A
/// type mismatch still leads to the entity, as it still links.
pub(super) fn entity_target(
    role: &str,
    target: &str,
    resolver: &EntityResolver<'_>,
) -> Option<ReferenceTarget> {
    let record = match resolver.resolve(role, target) {
        EntityResolution::Resolved(record) | EntityResolution::TypeMismatch(record) => record,
        EntityResolution::NotFound | EntityResolution::Contested(_) => return None,
    };
    let id = entity_id_of(target);
    Some(
        ReferenceTarget::in_document(
            record.display_text(&id),
            &record.doc_path,
            Some(rinx_ast::entity_anchor(target)),
        )
        .defined_as(rinx_index::DefinitionKey::Entity(id.clone()))
        .naming_entity(id),
    )
}

/// The id this reference names, for the display-text fallback.
///
/// Rebuilt rather than threaded through, because the resolver already proved
/// it parses — a target that did not would have been `NotFound`.
fn entity_id_of(target: &str) -> rinx_ast::EntityId {
    rinx_ast::EntityId::new(target)
        .expect("the resolver only returns a record for a target that parses")
}

/// The relative link from `doc_path` to `record`'s anchor.
pub(crate) fn entity_href(record: &EntityRecord, doc_path: &str, target: &str) -> String {
    format!(
        "{}#{}",
        rinx_index::relative_doc_href(&record.doc_path, doc_path),
        rinx_ast::entity_anchor(target)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use rinx_ast::EntityId;
    use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
    use rinx_index::ProjectIndex;
    use std::collections::BTreeMap;

    fn schema() -> EntitySchema {
        load_schema(
            r#"
            [[entity_type]]
            name = "req"

            [[entity_type]]
            name = "spec"

            [[role]]
            name = "req"
            types = ["req"]
            "#,
            &NoReservedNames,
        )
        .unwrap()
    }

    fn index(title: Option<&str>) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        index.entities.insert(
            EntityId::new("REQ_001").unwrap(),
            EntityRecord {
                relation_spans: BTreeMap::new(),
                type_name: "req".to_string(),
                doc_path: "specs/boot".to_string(),
                title: title.map(ToString::to_string),
                attributes: BTreeMap::new(),
                outgoing: BTreeMap::new(),
                uml: BTreeMap::new(),
            },
        );
        index.entities.insert(
            EntityId::new("SPEC_003").unwrap(),
            EntityRecord {
                relation_spans: BTreeMap::new(),
                type_name: "spec".to_string(),
                doc_path: "specs/boot".to_string(),
                title: None,
                attributes: BTreeMap::new(),
                outgoing: BTreeMap::new(),
                uml: BTreeMap::new(),
            },
        );
        index
    }

    fn render(
        role: &str,
        target: &str,
        display: &str,
        title: Option<&str>,
    ) -> (String, Vec<BrokenLink>) {
        let index = index(title);
        let schema = schema();
        let resolver = EntityResolver::new(&index, &schema);
        let mut html = String::new();
        let mut broken = Vec::new();
        render_inline_entity_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            role,
            RefText {
                display,
                target,
                link: true,
                span: None,
            },
            &resolver,
            "index",
            &mut broken,
        );
        (html, broken)
    }

    #[test]
    fn test_a_resolved_reference_links_to_the_entitys_anchor() {
        // Given / When
        let (html, broken) = render("req", "REQ_001", "REQ_001", None);

        // Then
        assert!(
            html.contains("href=\"specs/boot.html#entity-REQ_001\""),
            "unexpected html: {html}"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_a_bare_reference_shows_the_entitys_title() {
        // Given / When
        let (html, _) = render("req", "REQ_001", "REQ_001", Some("Boot quickly"));

        // Then
        assert!(html.contains(">Boot quickly<"), "unexpected html: {html}");
    }

    #[test]
    fn test_a_bare_reference_falls_back_to_the_id() {
        // Given — a type that maps no title
        let (html, _) = render("req", "REQ_001", "REQ_001", None);

        // Then
        assert!(html.contains(">REQ_001<"), "unexpected html: {html}");
    }

    #[test]
    fn test_an_explicit_title_wins_over_the_entitys_own() {
        // Given / When
        let (html, _) = render("req", "REQ_001", "the boot rule", Some("Boot quickly"));

        // Then
        assert!(html.contains(">the boot rule<"), "unexpected html: {html}");
    }

    #[test]
    fn test_the_type_is_carried_into_the_css_class() {
        // Given / When
        let (html, _) = render("req", "REQ_001", "REQ_001", None);

        // Then
        assert!(
            html.contains("xref entity entity-req"),
            "unexpected html: {html}"
        );
    }

    #[test]
    fn test_a_missing_target_renders_a_broken_link_and_reports_it() {
        // Given / When
        let (html, broken) = render("req", "NOWHERE", "NOWHERE", None);

        // Then
        assert!(html.contains("class=\"broken-link\""));
        assert_eq!(
            broken[0].kind,
            BrokenLinkKind::EntityReference("req".to_string())
        );
    }

    #[test]
    fn test_a_type_mismatch_links_anyway_and_reports_it() {
        // Given — the target exists, so refusing the link would help nobody
        let (html, broken) = render("req", "SPEC_003", "SPEC_003", None);

        // Then
        assert!(html.contains("class=\"reference internal\""));
        assert_eq!(
            broken[0].kind,
            BrokenLinkKind::EntityTypeMismatch {
                role: "req".to_string(),
                found_type: "spec".to_string(),
            }
        );
    }

    #[test]
    fn test_the_href_is_relative_to_the_referring_document() {
        // Given
        let index = index(None);
        let record = &index.entities[&EntityId::new("REQ_001").unwrap()];

        // When
        let href = entity_href(record, "guide/intro", "REQ_001");

        // Then
        assert_eq!(href, "../specs/boot.html#entity-REQ_001");
    }
}
