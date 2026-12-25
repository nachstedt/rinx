//! The one walk that finds a document's toctrees.
//!
//! The analyzer records them, places them in the outline and interleaves them
//! with the numbered elements, and the strict dependency check reads their
//! entries. Each refers to a toctree by its position in this order, so they
//! must agree on which toctrees a document has.

use crate::directive::Directive;
use crate::node::Node;
use crate::toctree::Toctree;
use crate::visit::walk_nodes;

/// Every toctree of `nodes` in document order, also those written inside
/// another block such as an admonition or a grid's card.
#[must_use]
pub fn collect_toctrees(nodes: &[Node]) -> Vec<&Toctree> {
    let mut toctrees = Vec::new();
    walk_nodes(nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::Toctree(toctree),
            ..
        } = node
        {
            toctrees.push(toctree);
        }
    });
    toctrees
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ToctreeFlag, ToctreeOptions};

    fn toctree(flag: ToctreeFlag) -> Toctree {
        let mut options = ToctreeOptions::default();
        options.set(flag);
        Toctree {
            entries: vec![],
            options,
        }
    }

    #[test]
    fn test_collect_toctrees_finds_nested_ones_in_document_order() {
        // Given a toctree inside a box, and one after it
        let nested = toctree(ToctreeFlag::Hidden);
        let last = toctree(ToctreeFlag::Glob);
        let nodes = vec![
            Node::directive(Directive::SeeAlso {
                body: vec![Node::directive(Directive::Toctree(nested.clone()))],
                classes: Vec::new(),
                name: None,
            }),
            Node::directive(Directive::Toctree(last.clone())),
        ];

        // When
        let found = collect_toctrees(&nodes);

        // Then
        assert_eq!(found, vec![&nested, &last]);
    }

    #[test]
    fn test_collect_toctrees_finds_none_in_a_document_without() {
        assert!(collect_toctrees(&[Node::Comment]).is_empty());
    }
}
