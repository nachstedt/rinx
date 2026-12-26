//! Pre-order traversal over a document's block-level nodes.
//!
//! # Scope
//!
//! This walker exists for the *collect matching nodes* use cases — the pipeline
//! phases that need to find every node of some kind anywhere in a document,
//! regardless of nesting, and that carry no state across the traversal:
//! [`crate::Directive::Uml`] extraction and validation being the original
//! two.
//!
//! [`for_each_child`] is the one-level step it is built from, and the step a
//! walk keeping state across the document builds on instead:
//! `rinx_scope`'s `DocumentScopes` brackets each domain object's body with
//! the scope it lends and reads the inline lists in between, and
//! `rinx_analyzer`'s `index_nodes` records each node list's target titles
//! before descending, neither of which a `FnMut(&Node)` visitor can express.
//! `rinx_renderer`'s `render_nodes` keeps a walk of its own, which decides how
//! each construct's children are drawn.
//!
//! Since every walk here goes through [`for_each_child`], whose match is
//! exhaustive, a container added later is descended into without anyone
//! remembering to.

use crate::children::{Child, for_each_child};
use crate::node::Node;

/// Visits `nodes` and every block-level node nested within them, in document
/// (pre-order) order: a container is passed to `visit` before its children.
///
/// Inline content is not traversed — no [`crate::InlineNode`] contains a
/// [`Node`].
///
/// # Examples
///
/// ```
/// use rinx_ast::{walk_nodes, ListItem, Node};
///
/// let nodes = vec![Node::BulletList {
///     bullet: '-',
///     items: vec![ListItem {
///         checkbox: None,
///         nodes: vec![Node::Comment],
///         block: None,
///     }],
///     classes: Vec::new(),
/// }];
///
/// let mut seen = 0;
/// walk_nodes(&nodes, &mut |_| seen += 1);
/// assert_eq!(seen, 2); // the list itself, then the nested comment
/// ```
///
/// The visited references share `nodes`' lifetime rather than being bound to
/// each call, so a visitor may collect them:
///
/// ```
/// use rinx_ast::{walk_nodes, Node};
///
/// let nodes = vec![Node::Transition { block: None }, Node::Comment];
/// let mut collected: Vec<&Node> = Vec::new();
/// walk_nodes(&nodes, &mut |node| collected.push(node));
/// assert_eq!(collected.len(), 2);
/// ```
pub fn walk_nodes<'a>(nodes: &'a [Node], visit: &mut impl FnMut(&'a Node)) {
    walk_nodes_with_siblings(nodes, &mut |siblings, index| visit(&siblings[index]));
}

/// [`walk_nodes`], passing each node as its position in the list holding it
/// rather than as the node alone.
///
/// For the passes that need a node's *neighbours* as well as the node — which
/// `.. _label:` targets stand directly before an element, or whether a node is
/// at the document's top level (its list is the document's own `nodes`).
/// The order is exactly [`walk_nodes`]'s, since that is implemented on this.
pub fn walk_nodes_with_siblings<'a>(nodes: &'a [Node], visit: &mut impl FnMut(&'a [Node], usize)) {
    for (index, node) in nodes.iter().enumerate() {
        visit(nodes, index);
        for_each_child(node, &mut |child| {
            if let Child::Nodes(children) = child {
                walk_nodes_with_siblings(children, visit);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admonition_kind::AdmonitionKind;
    use crate::definition_list_item::DefinitionListItem;
    use crate::directive::Directive;
    use crate::domain_object_body::DomainObjectBody;
    use crate::glossary_entry::{GlossaryEntry, GlossaryTerm};
    use crate::inline_node::InlineNode;
    use crate::list_item::ListItem;
    use crate::non_empty_vector::NonEmptyVector;
    use crate::table::{TableCell, TableRow};
    use crate::uml::{Uml, UmlSource};

    /// A `.. plantuml::` node whose body identifies it in assertions.
    fn diagram(body: &str) -> Node {
        Node::directive(Directive::Uml(Box::new(Uml::new(
            UmlSource::PlantUml,
            body.to_string(),
        ))))
    }

    /// Collects the templates of every diagram directive the walker visits.
    fn walk_diagram_bodies(nodes: &[Node]) -> Vec<String> {
        let mut bodies = Vec::new();
        walk_nodes(nodes, &mut |node| {
            if let Node::Directive {
                directive: Directive::Uml(uml),
                ..
            } = node
            {
                bodies.push(uml.template.clone());
            }
        });
        bodies
    }

    /// Wraps `inner` in a single-celled table row.
    fn row_with(inner: Vec<Node>) -> TableRow {
        TableRow {
            cells: vec![TableCell {
                colspan: 1,
                rowspan: 1,
                align: None,
                content: inner,
            }],
        }
    }

    #[test]
    fn test_walk_nodes_visits_top_level_nodes_in_document_order() {
        // Given
        let nodes = vec![
            diagram("first"),
            Node::Transition { block: None },
            diagram("second"),
        ];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["first", "second"]);
    }

    #[test]
    fn test_walk_nodes_visits_a_container_before_its_children() {
        // Given
        let nodes = vec![Node::BulletList {
            bullet: '-',
            items: vec![ListItem {
                checkbox: None,
                nodes: vec![Node::Transition { block: None }],
                block: None,
            }],
            classes: Vec::new(),
        }];

        // When
        let mut visited = Vec::new();
        walk_nodes(&nodes, &mut |node| visited.push(node.clone()));

        // Then — pre-order: the list, then its child.
        assert_eq!(visited.len(), 2);
        assert!(matches!(visited[0], Node::BulletList { .. }));
        assert_eq!(visited[1], Node::Transition { block: None });
    }

    #[test]
    fn test_walk_nodes_descends_into_admonition_bodies() {
        // Given — the case that the top-level-only scan used to miss.
        let nodes = vec![Node::directive(Directive::Admonition {
            kind: AdmonitionKind::Note,
            title: None,
            collapsible: None,
            body: vec![diagram("nested-in-note")],
            classes: Vec::new(),
            name: None,
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-note"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_version_change_bodies() {
        // Given
        use crate::version_change_kind::VersionChangeKind;
        let nodes = vec![Node::directive(Directive::VersionChange {
            kind: VersionChangeKind::Added,
            version: "1.0".to_string(),
            body: vec![diagram("nested-in-versionadded")],
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-versionadded"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_seealso_bodies() {
        // Given
        let nodes = vec![Node::directive(Directive::SeeAlso {
            body: vec![diagram("nested-in-seealso")],
            classes: Vec::new(),
            name: None,
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-seealso"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_bullet_list_items() {
        // Given
        let nodes = vec![Node::BulletList {
            bullet: '*',
            items: vec![
                ListItem {
                    checkbox: None,
                    nodes: vec![diagram("item-one")],
                    block: None,
                },
                ListItem {
                    checkbox: None,
                    nodes: vec![diagram("item-two")],
                    block: None,
                },
            ],
            classes: Vec::new(),
        }];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["item-one", "item-two"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_definition_list_definitions() {
        // Given
        let nodes = vec![Node::DefinitionList {
            classes: Vec::new(),
            items: vec![DefinitionListItem {
                further_definitions: Vec::new(),
                term: vec![InlineNode::Text("term".to_string())],
                definition: vec![diagram("nested-in-definition")],
                block: None,
            }],
        }];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-definition"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_option_list_descriptions() {
        // Given
        use crate::option_list_item::{OptionListItem, OptionSpec};
        let nodes = vec![Node::OptionList {
            items: vec![OptionListItem {
                options: vec![OptionSpec {
                    flag: "-h".to_string(),
                    argument: None,
                }],
                description: vec![diagram("nested-in-option-description")],
                block: None,
            }],
        }];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-option-description"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_block_quote_content() {
        // Given
        let nodes = vec![Node::BlockQuote {
            content: vec![diagram("nested-in-block-quote")],
            attribution: None,
            block: None,
            classes: Vec::new(),
        }];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-block-quote"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_grid_table_header_and_body_cells() {
        // Given
        let nodes = vec![Node::Table {
            header_rows: vec![row_with(vec![diagram("in-header")])],
            body_rows: vec![row_with(vec![diagram("in-body")])],
            block: None,
            classes: Vec::new(),
        }];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["in-header", "in-body"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_data_table_cells() {
        // Given
        let nodes = vec![Node::directive(Directive::DataTable {
            source: crate::TableSource::List,
            title: None,
            header_rows: 0,
            stub_columns: 0,
            widths: None,
            width: None,
            align: None,
            classes: Vec::new(),
            name: None,
            rows: vec![row_with(vec![diagram("in-list-table")])],
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["in-list-table"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_table_directive_header_and_body_rows() {
        // Given
        let nodes = vec![Node::directive(Directive::Table {
            title: None,
            widths: None,
            width: None,
            align: None,
            classes: Vec::new(),
            name: None,
            header_rows: vec![row_with(vec![diagram("in-header")])],
            body_rows: vec![row_with(vec![diagram("in-body")])],
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["in-header", "in-body"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_glossary_definitions() {
        // Given
        let nodes = vec![Node::directive(Directive::Glossary {
            entries: vec![GlossaryEntry {
                terms: vec![GlossaryTerm::unplaced("term")],
                definition: vec![diagram("nested-in-glossary")],
            }],
            sorted: false,
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-glossary"]);
    }

    #[test]
    fn test_walk_nodes_descends_into_domain_object_bodies() {
        // Given
        let nodes = vec![Node::directive(Directive::DomainObject {
            object: DomainObjectBody::CFunction {
                flags: crate::DescriptionFlags::default(),
                signatures: NonEmptyVector::single("int add(int a, int b)".into()),
                body: vec![diagram("nested-in-domain-object")],
            },
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["nested-in-domain-object"]);
    }

    #[test]
    fn test_walk_nodes_descends_through_several_levels_of_nesting() {
        // Given — a diagram buried three containers deep.
        let nodes = vec![Node::directive(Directive::SeeAlso {
            body: vec![Node::BulletList {
                bullet: '-',
                items: vec![ListItem {
                    checkbox: None,
                    nodes: vec![Node::directive(Directive::Admonition {
                        kind: AdmonitionKind::Warning,
                        title: None,
                        collapsible: None,
                        body: vec![diagram("deeply-nested")],
                        classes: Vec::new(),
                        name: None,
                    })],
                    block: None,
                }],
                classes: Vec::new(),
            }],
            classes: Vec::new(),
            name: None,
        })];

        // When
        let bodies = walk_diagram_bodies(&nodes);

        // Then
        assert_eq!(bodies, vec!["deeply-nested"]);
    }

    #[test]
    fn test_walk_nodes_visits_nothing_for_an_empty_document() {
        // Given
        let nodes: Vec<Node> = Vec::new();

        // When
        let mut visited = 0;
        walk_nodes(&nodes, &mut |_| visited += 1);

        // Then
        assert_eq!(visited, 0);
    }

    #[test]
    fn test_walk_nodes_does_not_descend_into_leaf_directives() {
        // Given — a directive family that carries no block-level children.
        let nodes = vec![
            Node::directive(Directive::CNamespacePop),
            Node::directive(Directive::StdProgram {
                name: Some("dis".to_string()),
            }),
            Node::directive(Directive::Unknown {
                name: "doctest".to_string(),
                argument: String::new(),
                body: "unparsed body".to_string(),
                source: ".. doctest::\n\n   unparsed body".to_string(),
            }),
        ];

        // When
        let mut visited = 0;
        walk_nodes(&nodes, &mut |_| visited += 1);

        // Then — the three directives themselves, and nothing more.
        assert_eq!(visited, 3);
    }

    #[test]
    fn test_walk_nodes_with_siblings_passes_each_node_with_its_list() {
        // Given a top-level comment, then an admonition holding a transition
        let nodes = vec![
            Node::Comment,
            Node::directive(Directive::SeeAlso {
                body: vec![Node::Transition { block: None }],
                classes: Vec::new(),
                name: None,
            }),
        ];

        // When
        let mut seen: Vec<(bool, usize)> = Vec::new();
        walk_nodes_with_siblings(&nodes, &mut |siblings, index| {
            seen.push((std::ptr::eq(siblings, nodes.as_slice()), index));
        });

        // Then — pre-order, and only the first two are in the top-level list
        assert_eq!(seen, vec![(true, 0), (true, 1), (false, 0)]);
    }
}
