//! The blocks a page consists of, each with the sections it is in.
//!
//! Sphinx puts the content of a `.. py:module::` on the page itself, so a
//! heading in it is one of the page's: it may be its title, toctrees list it,
//! and it has a number. Everything asking what the page's sections are and what
//! stands in them goes over [`page_blocks`], so that all of them agree.

use crate::directive::Directive;
use crate::document::Document;
use crate::domain_object_body::DomainObjectBody;
use crate::inline_node::title_text;
use crate::node::Node;
use crate::open_sections::OpenSections;
use crate::source_format::SourceFormat;

/// One block of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBlock<'a> {
    pub node: &'a Node,
    /// The headings of the sections it is in, the outermost first. A heading is
    /// in the section it starts.
    pub sections: Vec<&'a Node>,
}

/// The blocks of `nodes`, a document's or the content of a domain object, in
/// order. In place of each `.. py:module::` stand those of its content, whose
/// sections lie in the one around the module and end with it.
#[must_use]
pub fn page_blocks(nodes: &[Node]) -> Vec<PageBlock<'_>> {
    let mut blocks = Vec::new();
    add_blocks(nodes, &[], &mut blocks);
    blocks
}

/// The headings among the [`page_blocks`] of `nodes`.
#[must_use]
pub fn page_headings(nodes: &[Node]) -> Vec<&Node> {
    let nodes = page_blocks(nodes).into_iter().map(|block| block.node);
    nodes
        .filter(|node| matches!(node, Node::Heading { .. }))
        .collect()
}

/// The title of the page of `document` as plain text: its first level-1 heading,
/// or its docname where that heading shows no text. `None` without a heading.
#[must_use]
pub fn page_title(document: &Document) -> Option<String> {
    page_headings(&document.nodes)
        .into_iter()
        .find_map(|node| match node {
            Node::Heading { level: 1, text, .. } => {
                Some(title_text(text, SourceFormat::docname(&document.path)))
            }
            _ => None,
        })
}

/// Adds the blocks of `nodes`, a list in the sections `around`, to `blocks`.
fn add_blocks<'a>(nodes: &'a [Node], around: &[&'a Node], blocks: &mut Vec<PageBlock<'a>>) {
    let mut open: OpenSections<&Node> = OpenSections::default();
    for node in nodes {
        if let Some(kept) = node.sections_kept_open() {
            open.close_deeper_than(kept, |_, _| {});
        }
        if let Node::Heading { level, .. } = node {
            open.open(*level, node);
        }
        let sections: Vec<&Node> = around.iter().chain(open.iter()).copied().collect();
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::PyModule { body, .. },
                },
            ..
        } = node
        {
            add_blocks(body, &sections, blocks);
        } else {
            blocks.push(PageBlock { node, sections });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline_node::{InlineNode, inline_plain_text};
    use crate::module_options::ModuleOptions;

    fn heading(level: u8, title: &str) -> Node {
        Node::Heading {
            slug: None,
            name: None,
            level,
            text: vec![InlineNode::Text(title.to_string())],
            block: None,
            classes: Vec::new(),
        }
    }

    fn module(body: Vec<Node>) -> Node {
        Node::directive(Directive::DomainObject {
            object: DomainObjectBody::PyModule {
                name: "pkg".to_string(),
                options: ModuleOptions::default(),
                body,
            },
        })
    }

    fn title(node: &Node) -> String {
        match node {
            Node::Heading { text, .. } => inline_plain_text(text),
            _ => panic!("a heading: {node:?}"),
        }
    }

    /// The titles of the sections each block of `nodes` is in.
    fn sections(nodes: &[Node]) -> Vec<String> {
        page_blocks(nodes)
            .iter()
            .map(|block| {
                let titles: Vec<String> = block.sections.iter().map(|node| title(node)).collect();
                titles.join(">")
            })
            .collect()
    }

    #[test]
    fn test_page_blocks_close_sections_at_the_same_or_a_shallower_level() {
        // Given
        let nodes = [
            Node::Comment,
            heading(1, "A"),
            heading(3, "B"),
            Node::Comment,
            heading(2, "C"),
            Node::SectionEnd {
                level: 1,
                block: None,
            },
        ];

        // When / Then
        assert_eq!(sections(&nodes), ["", "A", "A>B", "A>B", "A>C", "A"]);
    }

    #[test]
    fn test_page_blocks_follow_the_sections_into_modules() {
        // Given a module in a module, the inner with a heading as shallow as
        // the one around both
        let inner = module(vec![heading(1, "C"), Node::Comment]);
        let nodes = [
            heading(1, "A"),
            module(vec![heading(2, "B"), inner, Node::Comment]),
            Node::Comment,
        ];

        // When / Then
        assert_eq!(sections(&nodes), ["A", "A>B", "A>B>C", "A>B>C", "A>B", "A"]);
    }

    #[test]
    fn test_page_headings_begin_with_one_in_a_module() {
        // Given
        let quote = Node::BlockQuote {
            content: vec![heading(1, "Lost")],
            attribution: None,
            block: None,
            classes: Vec::new(),
        };
        let nodes = [quote, module(vec![heading(1, "A")]), heading(1, "B")];

        // When
        let titles: Vec<String> = page_headings(&nodes).into_iter().map(title).collect();

        // Then
        assert_eq!(titles, ["A", "B"]);
        let document = Document::new("page.rst".to_string(), nodes.to_vec());
        assert_eq!(page_title(&document).as_deref(), Some("A"));
    }

    #[test]
    fn test_page_title_is_the_docname_where_the_title_shows_no_text() {
        // Given
        let document = Document::new("guide/logo.md".to_string(), vec![heading(1, "")]);
        let untitled = Document::new("guide/logo.md".to_string(), vec![heading(2, "")]);

        // When / Then
        assert_eq!(page_title(&document).as_deref(), Some("guide/logo"));
        assert_eq!(page_title(&untitled), None);
    }
}
