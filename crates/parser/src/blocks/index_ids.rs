//! Assigns anchor ids to `.. index::` directives in document order, and then
//! to the inline roles whose general-index entries need an anchor too: the
//! registry roles (`:pep:`, `:rfc:`, `:cve:`, `:cwe:`) and `:index:`.
//!
//! A `.. index::` directive marks a bare location with no content-derived
//! identity (unlike a glossary term or a domain object's name), so an id is
//! minted here, once, right after parsing — rather than having the analyzer
//! and renderer each independently re-derive the same positional counter by
//! walking the tree in lockstep, which would silently desync if either one's
//! recursion shape ever drifted from the other's.

use rinx_ast::{
    ChildMut, Directive, InlineNode, Node, for_each_child_mut, for_each_inline_list_mut,
    for_each_inline_node_mut,
};

/// Walks `nodes` mutably, in document order, assigning `format!("index-{n}")`
/// to every `Directive::Index`'s `id` field, wherever it is nested.
/// Descends through [`for_each_child_mut`], the mutable twin of the
/// [`rinx_ast::for_each_child`] that `rinx_analyzer::index_nodes` descends
/// through, so every `.. index::` the analyzer records has an id here.
///
/// The assigned id is unique **within this document only** — pair it with
/// `doc_path` wherever it's used downstream.
pub(super) fn assign_index_ids(nodes: &mut [Node], counter: &mut usize) {
    for node in nodes {
        if let Node::Directive {
            directive: Directive::Index { id, .. },
            ..
        } = node
        {
            *id = format!("index-{counter}");
            *counter += 1;
        }
        for_each_child_mut(node, &mut |child| {
            if let ChildMut::Nodes(children) = child {
                assign_index_ids(children, counter);
            }
        });
    }
}

/// Gives every registry role and `:index:` role in `nodes` its anchor id, in
/// document order among themselves, continuing the numbering
/// [`assign_index_ids`] left in `counter`.
///
/// Sphinx numbers both kinds from one per-document counter, so the two
/// share it here and no id can repeat. A second walk rather than one
/// interleaved with the first, because the analyzer finds these roles with
/// the inline walker, whose reach this one shares. The order differs from
/// Sphinx's when both kinds appear; an anchor's name is not something a
/// reader links to.
///
/// Runs after substitutions are resolved, so each use of a `replace`
/// definition holding a `:pep:` or an `:index:` gets an anchor of its own,
/// and after refused roles are lowered, so an `:index:` whose entry was
/// refused still gets the anchor Sphinx gives it.
pub(super) fn assign_inline_index_ids(nodes: &mut [Node], counter: &mut usize) {
    for_each_inline_list_mut(nodes, &mut |list| {
        for_each_inline_node_mut(list, &mut |node| {
            if let InlineNode::RegistryReference { index_id, .. }
            | InlineNode::IndexReference { index_id, .. } = node
            {
                *index_id = format!("index-{counter}");
                *counter += 1;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{
        AdmonitionKind, DomainObjectBody, IndexEntry, ListItem, NonEmptyVector, TableCell, TableRow,
    };

    fn index_directive() -> Node {
        Node::directive(Directive::Index {
            entries: vec![IndexEntry::Term {
                primary: "x".to_string(),
                subentry: None,
                main: false,
            }],
            id: String::new(),
        })
    }

    fn id_of(node: &Node) -> &str {
        if let Node::Directive {
            directive: Directive::Index { id, .. },
            ..
        } = node
        {
            id
        } else {
            panic!("Expected Index directive");
        }
    }

    #[test]
    fn test_assign_index_ids_assigns_sequential_ids_at_top_level() {
        // Given
        let mut nodes = vec![index_directive(), index_directive()];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        assert_eq!(id_of(&nodes[0]), "index-0");
        assert_eq!(id_of(&nodes[1]), "index-1");
        assert_eq!(counter, 2);
    }

    #[test]
    fn test_assign_index_ids_recurses_into_bullet_list() {
        // Given
        let mut nodes = vec![Node::BulletList {
            bullet: '-',
            items: vec![ListItem {
                checkbox: None,
                nodes: vec![index_directive()],
                block: None,
            }],
            classes: Vec::new(),
        }];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        if let Node::BulletList { items, .. } = &nodes[0] {
            assert_eq!(id_of(&items[0].nodes[0]), "index-0");
        } else {
            panic!("Expected BulletList");
        }
    }

    #[test]
    fn test_assign_index_ids_recurses_into_admonition_body() {
        // Given
        let mut nodes = vec![Node::directive(Directive::Admonition {
            kind: AdmonitionKind::Note,
            title: None,
            collapsible: None,
            body: vec![index_directive()],
            classes: Vec::new(),
            name: None,
        })];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        if let Node::Directive {
            directive: Directive::Admonition { body, .. },
            ..
        } = &nodes[0]
        {
            assert_eq!(id_of(&body[0]), "index-0");
        } else {
            panic!("Expected Admonition");
        }
    }

    #[test]
    fn test_assign_index_ids_recurses_into_domain_object_body() {
        // Given
        let mut nodes = vec![Node::directive(Directive::DomainObject {
            object: DomainObjectBody::PyFunction {
                is_async: false,
                flags: rinx_ast::DescriptionFlags::default(),
                module: None,
                signatures: NonEmptyVector::single("foo()".to_string()),
                is_decorator: false,
                body: vec![index_directive()],
            },
        })];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        if let Node::Directive {
            directive: Directive::DomainObject { object: obj, .. },
            ..
        } = &nodes[0]
        {
            assert_eq!(id_of(&obj.body()[0]), "index-0");
        } else {
            panic!("Expected DomainObject");
        }
    }

    #[test]
    fn test_assign_index_ids_recurses_into_table_cells() {
        // Given
        let mut nodes = vec![Node::Table {
            header_rows: vec![],
            body_rows: vec![TableRow {
                cells: vec![TableCell {
                    colspan: 1,
                    rowspan: 1,
                    align: None,
                    content: vec![index_directive()],
                }],
            }],
            block: None,
            classes: Vec::new(),
        }];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        if let Node::Table { body_rows, .. } = &nodes[0] {
            assert_eq!(id_of(&body_rows[0].cells[0].content[0]), "index-0");
        } else {
            panic!("Expected Table");
        }
    }

    #[test]
    fn test_assign_index_ids_orders_ids_by_document_order_across_containers() {
        // Given — a top-level Index directive followed by one nested in a bullet list
        let mut nodes = vec![
            index_directive(),
            Node::BulletList {
                bullet: '-',
                items: vec![ListItem {
                    checkbox: None,
                    nodes: vec![index_directive()],
                    block: None,
                }],
                classes: Vec::new(),
            },
        ];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        assert_eq!(id_of(&nodes[0]), "index-0");
        if let Node::BulletList { items, .. } = &nodes[1] {
            assert_eq!(id_of(&items[0].nodes[0]), "index-1");
        } else {
            panic!("Expected BulletList");
        }
    }

    #[test]
    fn test_assign_index_ids_recurses_into_block_quote_content() {
        // Given
        let mut nodes = vec![Node::BlockQuote {
            content: vec![index_directive()],
            attribution: None,
            block: None,
            classes: Vec::new(),
        }];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        let Node::BlockQuote { content, .. } = &nodes[0] else {
            panic!("Expected BlockQuote");
        };
        assert_eq!(id_of(&content[0]), "index-0");
    }

    #[test]
    fn test_assign_index_ids_recurses_into_option_list_descriptions() {
        // Given
        let mut nodes = vec![Node::OptionList {
            items: vec![rinx_ast::OptionListItem {
                options: vec![],
                description: vec![index_directive()],
                block: None,
            }],
        }];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        let Node::OptionList { items } = &nodes[0] else {
            panic!("Expected OptionList");
        };
        assert_eq!(id_of(&items[0].description[0]), "index-0");
    }

    #[test]
    fn test_assign_index_ids_recurses_into_glossary_definitions() {
        // Given
        let mut nodes = vec![Node::directive(Directive::Glossary {
            entries: vec![rinx_ast::GlossaryEntry {
                terms: vec![rinx_ast::GlossaryTerm::unplaced("term")],
                definition: vec![index_directive()],
            }],
            sorted: false,
        })];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);

        // Then
        let Node::Directive {
            directive: Directive::Glossary { entries, .. },
            ..
        } = &nodes[0]
        else {
            panic!("Expected Glossary");
        };
        assert_eq!(id_of(&entries[0].definition[0]), "index-0");
    }

    fn pep_paragraph() -> Node {
        Node::paragraph(vec![InlineNode::RegistryReference {
            target: rinx_ast::RegistryTarget::parse(rinx_ast::Registry::Pep, "8").unwrap(),
            display: None,
            index_id: String::new(),
            span: None,
        }])
    }

    fn pep_id_of(node: &Node) -> &str {
        let Node::Paragraph {
            content: inlines, ..
        } = node
        else {
            panic!("Expected Paragraph")
        };
        let InlineNode::RegistryReference { index_id, .. } = &inlines[0] else {
            panic!("Expected RegistryReference")
        };
        index_id
    }

    #[test]
    fn test_assign_inline_index_ids_continues_the_directive_counter() {
        // Given a directive and two roles
        let mut nodes = vec![pep_paragraph(), index_directive(), pep_paragraph()];
        let mut counter = 0;

        // When
        assign_index_ids(&mut nodes, &mut counter);
        assign_inline_index_ids(&mut nodes, &mut counter);

        // Then — no id repeats
        assert_eq!(id_of(&nodes[1]), "index-0");
        assert_eq!(pep_id_of(&nodes[0]), "index-1");
        assert_eq!(pep_id_of(&nodes[2]), "index-2");
    }

    #[test]
    fn test_assign_inline_index_ids_reaches_a_glossary_definition() {
        // Given a role where `assign_index_ids` does not look
        let mut nodes = vec![Node::directive(Directive::Glossary {
            entries: vec![rinx_ast::GlossaryEntry {
                terms: vec![rinx_ast::GlossaryTerm::unplaced("term")],
                definition: vec![pep_paragraph()],
            }],
            sorted: false,
        })];
        let mut counter = 0;

        // When
        assign_inline_index_ids(&mut nodes, &mut counter);

        // Then
        let Node::Directive {
            directive: Directive::Glossary { entries, .. },
            ..
        } = &nodes[0]
        else {
            unreachable!()
        };
        assert_eq!(pep_id_of(&entries[0].definition[0]), "index-0");
    }

    #[test]
    fn test_assign_inline_index_ids_numbers_index_roles_among_registry_roles() {
        // Given an `:index:` between two `:pep:`s in one paragraph
        let mut inlines = vec![InlineNode::IndexReference {
            title: "x".to_string(),
            entries: Vec::new(),
            index_id: String::new(),
            span: None,
        }];
        let Node::Paragraph { content: pep, .. } = pep_paragraph() else {
            unreachable!()
        };
        inlines.insert(0, pep[0].clone());
        inlines.push(pep[0].clone());
        let mut nodes = vec![Node::paragraph(inlines)];
        let mut counter = 3;

        // When
        assign_inline_index_ids(&mut nodes, &mut counter);

        // Then — document order, continuing the counter
        let Node::Paragraph {
            content: inlines, ..
        } = &nodes[0]
        else {
            unreachable!()
        };
        let ids: Vec<&str> = inlines
            .iter()
            .map(|node| match node {
                InlineNode::RegistryReference { index_id, .. }
                | InlineNode::IndexReference { index_id, .. } => index_id.as_str(),
                _ => panic!("unexpected {node:?}"),
            })
            .collect();
        assert_eq!(ids, vec!["index-3", "index-4", "index-5"]);
        assert_eq!(counter, 6);
    }

    #[test]
    fn test_assign_inline_index_ids_numbers_nested_roles_in_document_order() {
        // Given — one inside emphasis, one after it
        let role = |id: &str| InlineNode::IndexReference {
            title: "x".to_string(),
            entries: Vec::new(),
            index_id: id.to_string(),
            span: None,
        };
        let paragraph = |first: &str, second: &str| {
            Node::paragraph(vec![InlineNode::Emphasis(vec![role(first)]), role(second)])
        };
        let mut nodes = vec![paragraph("", "")];

        // When
        assign_inline_index_ids(&mut nodes, &mut 3);

        // Then
        assert_eq!(nodes, [paragraph("index-3", "index-4")]);
    }
}
