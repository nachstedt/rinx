//! The section each block of a page is in, followed while the page is written.

use std::rc::Rc;

use rinx_ast::{DocumentAnchors, Node, OpenSections, SectionId, inline_plain_text, page_headings};

use super::render_nodes;
use crate::RenderCtx;

/// The section that a block of the page is in.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CurrentSection {
    /// Its id. `None` before the first heading.
    pub(crate) id: Option<SectionId>,
    /// Its heading for the search, where the page goes on in it: what
    /// [`heading_again`] makes.
    again: String,
}

impl CurrentSection {
    /// Where a page of `nodes` begins, in no section yet.
    pub(crate) fn before_the_first(nodes: &[Node]) -> Self {
        Self {
            id: None,
            again: page_headings(nodes)
                .first()
                .map_or_else(String::new, |title| heading_again(title, None)),
        }
    }

    /// Has the search find what is written from `at` in the page in this
    /// section, whichever the last heading before it is.
    fn go_on(&self, at: usize, ctx: &mut RenderCtx<'_>) {
        if ctx.index.search && !self.again.is_empty() {
            ctx.search_headings.push((at, self.again.clone()));
        }
    }
}

/// The sections open at the block being rendered of one node list.
pub(super) struct PageSections {
    /// The section the list itself is in.
    around: Rc<CurrentSection>,
    open: OpenSections<Rc<CurrentSection>>,
}

impl PageSections {
    /// At the start of a list that is in the section `around`.
    pub(super) fn inside(around: &Rc<CurrentSection>) -> Self {
        Self {
            around: Rc::clone(around),
            open: OpenSections::default(),
        }
    }

    /// Goes on to `node`, the next one of the list, which is written from `at`
    /// in the page: sets [`RenderCtx::current_section`], and has the search find
    /// what follows an embedded text in the section around it.
    ///
    /// A heading where none may stand starts no section, and ends none.
    pub(super) fn pass(&mut self, node: &Node, at: usize, ctx: &mut RenderCtx<'_>) {
        let id = ctx.anchors.section(node);
        if matches!(node, Node::Heading { .. }) && id.is_none() {
            return;
        }
        let Some(kept) = node.sections_kept_open() else {
            return;
        };
        self.open.close_deeper_than(kept, |_, _| {});
        if let Node::Heading { level, .. } = node {
            let section = CurrentSection {
                id: id.cloned(),
                again: heading_again(node, id),
            };
            self.open.open(*level, Rc::new(section));
        }
        ctx.current_section = Rc::clone(self.open.innermost().unwrap_or(&self.around));
        if matches!(node, Node::SectionEnd { .. }) {
            Rc::clone(&ctx.current_section).go_on(at, ctx);
        }
    }
}

/// Renders `content`, a domain object's, whose sections end with it: what
/// follows the object is in the section around it again.
pub(crate) fn render_object_content(html: &mut String, content: &[Node], ctx: &mut RenderCtx<'_>) {
    let around = Rc::clone(&ctx.current_section);
    render_nodes(html, content, ctx);
    if ctx.current_section != around {
        around.go_on(html.len(), ctx);
        ctx.current_section = around;
    }
}

/// The section that the first heading of the page of `nodes` starts.
pub(crate) fn title_section<'a>(
    nodes: &[Node],
    anchors: &'a DocumentAnchors,
) -> Option<&'a SectionId> {
    anchors.section(page_headings(nodes).first()?)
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
                let mut sections = PageSections::inside(&ctx.current_section);
                let at_each: Vec<_> = (0..nodes.len())
                    .map(|at| {
                        sections.pass(&nodes[at], 10 * at, ctx);
                        let id = ctx.current_section.id.as_ref();
                        id.map(|id| id.as_str().to_string())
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
    fn test_title_section_passes_over_what_is_above_it() {
        // Given
        let nodes = [Node::Comment, heading(2, "A"), heading(1, "B")];
        let anchors = DocumentAnchors::of(&nodes);

        // When / Then
        let title = title_section(&nodes, &anchors);
        assert_eq!(title.map(SectionId::as_str), Some("a"));
        assert_eq!(title_section(&nodes[..1], &anchors), None);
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

    #[test]
    fn test_before_the_first_has_the_title_of_the_page_for_the_search() {
        // Given / When
        let before = CurrentSection::before_the_first(&[heading(1, "A")]);

        // Then
        assert_eq!(before.id, None);
        assert_eq!(before.again, heading_again(&heading(1, "A"), None));
        assert_eq!(
            CurrentSection::before_the_first(&[]),
            CurrentSection::default()
        );
    }

    #[test]
    fn test_render_object_content_goes_back_to_the_section_around_the_object() {
        // Given
        let source = "Page\n====\n\n.. py:class:: K\n\n   Usage\n   -----\n\n   \
                      .. py:method:: m()\n\n      Inner\n      ~~~~~\n\n   In usage.\n\nIn page.\n\n\
                      .. py:class:: L\n\n   Text.\n";
        let ctx = rinx_parser::ParseCtx::default();
        let doc = rinx_parser::parse("page.rst", source, &ctx).document;
        let index = ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        };

        // When
        let searched = crate::render(&doc, &index, &doc.path).marked_html;

        // Then — an object without a section repeats none
        let searched = searched.expect("a page of its own for the search");
        let headings: Vec<&str> = searched
            .lines()
            .filter(|line| line.starts_with("<h"))
            .filter_map(|line| {
                line.split_once("data-pagefind-title=")
                    .map(|(_, title)| title)
            })
            .collect();
        assert_eq!(headings, ["\"Usage\"></h2>", "\"Page\"></h1>"]);
    }
}
