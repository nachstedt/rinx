//! The section each top-level block of a page is in, followed while the page is
//! written.

use rinx_ast::{Node, OpenSections, SectionId, inline_plain_text};

use crate::RenderCtx;

/// The sections open at the block being rendered, each with the place of its
/// heading in the document's nodes and its id.
#[derive(Default)]
pub(super) struct PageSections {
    open: OpenSections<(usize, Option<SectionId>)>,
}

impl PageSections {
    /// Goes on to `nodes[index]`, one of the document's own, which is written
    /// from `at` in the page: sets [`RenderCtx::current_section`], and has the
    /// search find what follows an embedded text in the section around it.
    pub(super) fn pass(
        &mut self,
        nodes: &[Node],
        index: usize,
        at: usize,
        ctx: &mut RenderCtx<'_>,
    ) {
        let node = &nodes[index];
        let Some(kept) = node.sections_kept_open() else {
            return;
        };
        self.open.close_deeper_than(kept, |_, _| {});
        if let Node::Heading { level, .. } = node {
            let id = ctx.anchors.sections().get(&index).cloned();
            self.open.open(*level, (index, id));
        }
        let (heading, id) = match self.open.innermost() {
            Some((heading, id)) => (nodes.get(*heading), id.clone()),
            None => (first_heading(nodes), None),
        };
        if let (Node::SectionEnd { .. }, Some(heading), true) = (node, heading, ctx.index.search) {
            let again = heading_again(heading, id.as_ref());
            ctx.search_headings.push((at, again));
        }
        ctx.current_section = id;
    }
}

/// The first heading of `nodes`, whose text is the page's title.
fn first_heading(nodes: &[Node]) -> Option<&Node> {
    nodes
        .iter()
        .find(|node| matches!(node, Node::Heading { .. }))
}

/// `heading`, whose section is `id`, as Pagefind reads it where the page goes on
/// in that section: with its title in an attribute, so that none of its words
/// counts twice. In no section, `heading` is the page's title and names no place
/// in it.
fn heading_again(heading: &Node, id: Option<&SectionId>) -> String {
    let Node::Heading { level, text, .. } = heading else {
        return String::new();
    };
    let tag = format!("h{}", level.clamp(&1, &6));
    let id = id.map_or("", SectionId::as_str);
    let id = html_escape::encode_double_quoted_attribute(id);
    let title = inline_plain_text(text);
    let title = html_escape::encode_double_quoted_attribute(&title);
    format!("<{tag} id=\"{id}\" data-pagefind-title=\"{title}\"></{tag}>\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EmbeddedAssets;
    use crate::blocks::render_test_support::with_ctx_over;
    use rinx_ast::{InlineNode, ResolvedLanguage};
    use rinx_index::ProjectIndex;

    fn heading(level: u8, title: &str) -> Node {
        Node::Heading {
            level,
            name: None,
            text: vec![InlineNode::Text(title.to_string())],
            slug: None,
            block: None,
            classes: Vec::new(),
        }
    }

    const fn section_end(level: u8) -> Node {
        Node::SectionEnd { level, block: None }
    }

    #[test]
    fn test_pass_follows_the_section_and_goes_back_behind_an_embedded_text() {
        // Given
        let nodes = vec![
            heading(1, "A"),
            heading(2, "Embedded"),
            section_end(1),
            Node::Comment,
            heading(1, "B"),
            section_end(0),
        ];

        for search in [true, false] {
            let index = ProjectIndex {
                search,
                ..ProjectIndex::default()
            };
            let (language, assets) = (ResolvedLanguage::None, EmbeddedAssets::default());
            with_ctx_over(&nodes, &index, "a.md", language, &assets, |ctx| {
                // When
                let mut sections = PageSections::default();
                let at_each: Vec<_> = (0..nodes.len())
                    .map(|at| {
                        sections.pass(&nodes, at, 10 * at, ctx);
                        ctx.current_section
                            .clone()
                            .map(|id| id.as_str().to_string())
                    })
                    .collect();

                // Then
                let expected = ["a", "embedded", "a", "a", "b", ""];
                let at_each: Vec<_> = at_each
                    .iter()
                    .map(|id| id.as_deref().unwrap_or(""))
                    .collect();
                assert_eq!(at_each, expected);
                let places: Vec<_> = ctx.search_headings.iter().map(|(at, _)| *at).collect();
                assert_eq!(places, if search { vec![20, 50] } else { vec![] });
            });
        }
    }

    #[test]
    fn test_first_heading_passes_over_what_is_above_it() {
        // Given
        let nodes = [Node::Comment, heading(2, "A"), heading(1, "B")];

        // When / Then
        assert_eq!(first_heading(&nodes), Some(&nodes[1]));
        assert_eq!(first_heading(&nodes[..1]), None);
    }

    #[test]
    fn test_heading_again_has_its_title_in_an_attribute() {
        // Given
        let id = SectionId::from_title("A b");

        // When / Then
        assert_eq!(
            heading_again(&heading(7, "A \"b\""), Some(&id)),
            "<h6 id=\"a-b\" data-pagefind-title=\"A &quot;b&quot;\"></h6>\n"
        );
        assert_eq!(
            heading_again(&heading(1, "A"), None),
            "<h1 id=\"\" data-pagefind-title=\"A\"></h1>\n"
        );
        assert_eq!(heading_again(&Node::Comment, None), "");
    }
}
