//! The headings of one document that a Markdown link may name by their slugs.

use std::collections::BTreeMap;

use rinx_ast::{Directive, DocumentAnchors, Node, inline_plain_text, walk_nodes};
use rinx_index::LinkedHeading;

/// Each heading of `nodes`, a document's, that has a slug, by that slug. Its
/// id is what `anchors` gives it, so that a link and the page agree.
///
/// A heading in the content of a domain object has no other id than its slug.
#[must_use]
pub(super) fn headings_by_slug(
    nodes: &[Node],
    anchors: &DocumentAnchors,
) -> BTreeMap<String, LinkedHeading> {
    let mut found = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        if let Node::Heading {
            slug: Some(slug),
            text,
            ..
        } = node
            && let Some(id) = anchors.sections().get(&index)
        {
            let heading = LinkedHeading {
                id: id.as_str().to_string(),
                title: inline_plain_text(text),
            };
            found.insert(slug.as_str().to_string(), heading);
            continue;
        }
        walk_nodes(std::slice::from_ref(node), &mut |node| {
            let (slug, id, text) = match node {
                Node::Heading {
                    slug: Some(slug),
                    text,
                    ..
                } => (slug, None, text),
                Node::Directive {
                    directive: Directive::Rubric(rubric),
                    ..
                } => match &rubric.slug {
                    Some(slug) => (slug, anchors.rubric(rubric), &rubric.title),
                    None => return,
                },
                _ => return,
            };
            let heading = LinkedHeading {
                id: id.map_or(slug.as_str(), |id| id.as_str()).to_string(),
                title: inline_plain_text(text),
            };
            found.insert(slug.as_str().to_string(), heading);
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slugs of the page `page.md` written as `source`, with a slug for
    /// every heading, each as `slug -> id: title`.
    fn slugs_of(source: &str) -> Vec<String> {
        let config = rinx_parser::load_parser_config("[myst]\nheading_anchors = 6").unwrap();
        let ctx = rinx_parser::ParseCtx::default().with_parser_config(&config);
        let document = rinx_parser::parse("page.md", source, &ctx).document;
        headings_by_slug(&document.nodes, &DocumentAnchors::of(&document.nodes))
            .into_iter()
            .map(|(slug, heading)| format!("{slug} -> {}: {}", heading.id, heading.title))
            .collect()
    }

    #[test]
    fn test_headings_by_slug_leads_to_the_id_of_the_section() {
        // Given
        let source = "# Ärger\n\n## The *title*\n\n## The title\n";

        // When
        let slugs = slugs_of(source);

        // Then
        assert_eq!(
            slugs,
            [
                "the-title -> the-title: The title",
                "the-title-1 -> the-title-1: The title",
                "ärger -> arger: Ärger",
            ]
        );
    }

    #[test]
    fn test_headings_by_slug_finds_those_that_are_no_sections() {
        // Given
        let source = "# Top\n\n> ## Ü quoted\n\n```{py:function} f\n## Ü inside\n```\n";

        // When
        let slugs = slugs_of(source);

        // Then — only the first of them has an id of its own
        assert_eq!(
            slugs,
            [
                "top -> top: Top",
                "ü-inside -> ü-inside: Ü inside",
                "ü-quoted -> u-quoted: Ü quoted",
            ]
        );
    }

    #[test]
    fn test_headings_by_slug_is_empty_without_slugs() {
        // Given
        let document = rinx_parser::parse(
            "page.rst",
            "Title\n=====\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;

        // When
        let slugs = headings_by_slug(&document.nodes, &DocumentAnchors::of(&document.nodes));

        // Then
        assert!(slugs.is_empty());
    }
}
