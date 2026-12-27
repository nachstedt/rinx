//! Recording what one document contributes to `numfig` numbering: the
//! [`NumberingStep`]s the project-wide walk takes through it, and the labels a
//! `:numref:` may name in it.
//!
//! A per-document pass inside `analyze()`, because both halves depend only on
//! this document. The numbers themselves cannot be assigned here — Sphinx counts
//! across the whole toctree — which is [`super::element_numbering`]'s job.
//!
//! Elements are found by [`rinx_ast::enumerable_elements`], the same function
//! the renderer calls to find the captions it writes numbers into; an
//! element's position in its result is the ordinal both sides key a number on.

use std::collections::BTreeMap;

use rinx_ast::{
    Document, DocumentAnchors, Node, SectionId, TargetName, collect_toctrees, enumerable_elements,
    page_blocks, preceding_labels, walk_nodes_with_siblings,
};
use rinx_index::{NumberingStep, NumrefSubject, NumrefTarget};

/// What one document contributes: its steps, in document order, and the
/// targets its labels name.
pub(super) struct DocumentNumbering {
    pub steps: Vec<NumberingStep>,
    pub targets: BTreeMap<TargetName, NumrefTarget>,
}

/// Records `doc`'s numbering steps and the labels a `:numref:` may name.
pub(super) fn collect_numbering(doc: &Document, anchors: &DocumentAnchors) -> DocumentNumbering {
    let elements = enumerable_elements(&doc.nodes);
    let mut targets = BTreeMap::new();

    for (ordinal, element) in elements.iter().enumerate() {
        for label in &element.labels {
            targets.insert(
                (*label).clone(),
                NumrefTarget {
                    doc_path: doc.path.clone(),
                    subject: NumrefSubject::Element {
                        ordinal,
                        kind: element.kind,
                    },
                },
            );
        }
    }
    walk_nodes_with_siblings(&doc.nodes, &mut |siblings, index| {
        let Some(id) = anchors.section(&siblings[index]) else {
            return;
        };
        for label in preceding_labels(siblings, index) {
            targets.insert(
                label.clone(),
                NumrefTarget {
                    doc_path: doc.path.clone(),
                    subject: NumrefSubject::Section(id.clone()),
                },
            );
        }
    });

    // One pass over the page's blocks interleaves the toctrees with the
    // elements. Of the two inside one block, the elements come first.
    let mut steps = Vec::new();
    let mut toctree_position = 0;
    for block in page_blocks(&doc.nodes) {
        let sections = section_ids(&block.sections, anchors);
        let node = std::slice::from_ref(block.node);
        for element in enumerable_elements(node) {
            steps.push(NumberingStep::Element {
                kind: element.kind,
                sections: sections.clone(),
            });
        }
        for _ in collect_toctrees(node) {
            steps.push(NumberingStep::Toctree {
                position: toctree_position,
                sections: sections.clone(),
            });
            toctree_position += 1;
        }
    }

    DocumentNumbering { steps, targets }
}

/// The ids of the sections that `headings` start.
fn section_ids(headings: &[&Node], anchors: &DocumentAnchors) -> Vec<SectionId> {
    let ids = headings
        .iter()
        .filter_map(|heading| anchors.section(heading));
    ids.cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{
        AssetUri, Directive, EnumerableKind, Figure, ImageOptions, InlineNode, Toctree,
    };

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

    fn figure(caption: &str) -> Node {
        let mut figure = Figure::new(ImageOptions::new(AssetUri::new("a.png")));
        figure.caption = Some(vec![InlineNode::Text(caption.to_string())]);
        Node::directive(Directive::Figure(Box::new(figure)))
    }

    fn target(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    fn toctree() -> Node {
        Node::directive(Directive::Toctree(Toctree::default()))
    }

    fn id(title: &str) -> SectionId {
        SectionId::from_title(title)
    }

    #[test]
    fn test_steps_interleave_elements_and_toctrees_in_document_order() {
        // Given
        let doc = Document::new(
            "index.rst".to_string(),
            vec![
                heading(1, "Root"),
                figure("Before"),
                toctree(),
                figure("After"),
            ],
        );

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        let root = vec![id("Root")];
        assert_eq!(
            numbering.steps,
            vec![
                NumberingStep::Element {
                    kind: EnumerableKind::Figure,
                    sections: root.clone(),
                },
                NumberingStep::Toctree {
                    position: 0,
                    sections: root.clone(),
                },
                NumberingStep::Element {
                    kind: EnumerableKind::Figure,
                    sections: root,
                },
            ]
        );
    }

    #[test]
    fn test_an_element_nested_in_a_container_is_placed_by_its_ancestor() {
        // Given a figure inside an admonition under a subsection
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![
                heading(1, "Guide"),
                heading(2, "Usage"),
                Node::directive(Directive::SeeAlso {
                    body: vec![figure("Nested")],
                    classes: Vec::new(),
                    name: None,
                }),
            ],
        );

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        assert_eq!(
            numbering.steps,
            vec![NumberingStep::Element {
                kind: EnumerableKind::Figure,
                sections: vec![id("Guide"), id("Usage")],
            }]
        );
    }

    #[test]
    fn test_a_toctree_nested_in_a_container_is_a_step_with_the_next_position() {
        // Given a toctree, and one inside an admonition
        let doc = Document::new(
            "index.rst".to_string(),
            vec![
                heading(1, "Root"),
                toctree(),
                Node::directive(Directive::SeeAlso {
                    body: vec![toctree()],
                    classes: Vec::new(),
                    name: None,
                }),
            ],
        );

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        assert_eq!(
            numbering.steps,
            [0, 1].map(|position| NumberingStep::Toctree {
                position,
                sections: vec![id("Root")],
            })
        );
    }

    #[test]
    fn test_labels_name_elements_by_ordinal_and_headings_by_section() {
        // Given
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![
                target("guide-label"),
                heading(1, "Guide"),
                figure("First"),
                target("second-fig"),
                figure("Second"),
            ],
        );

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        assert_eq!(
            numbering.targets[&TargetName::new("second-fig")].subject,
            NumrefSubject::Element {
                ordinal: 1,
                kind: EnumerableKind::Figure,
            }
        );
        assert_eq!(
            numbering.targets[&TargetName::new("guide-label")],
            NumrefTarget {
                doc_path: "guide.rst".to_string(),
                subject: NumrefSubject::Section(id("Guide")),
            }
        );
    }

    #[test]
    fn test_section_ids_are_those_of_the_headings() {
        // Given
        let nodes = [heading(1, "A"), heading(2, "A"), Node::Comment];
        let anchors = DocumentAnchors::of(&nodes);

        // When
        let ids = section_ids(&[&nodes[0], &nodes[1]], &anchors);

        // Then
        let ids: Vec<&str> = ids.iter().map(SectionId::as_str).collect();
        assert_eq!(ids, ["a", "a-1"]);
    }

    #[test]
    fn test_what_is_in_a_module_is_a_step_in_the_modules_sections() {
        // Given a module in a module
        let source = "A\n=\n\n.. py:module:: m\n\n   B\n   -\n\n   .. figure:: a.png\n\n      One\n\n   \
                      .. toctree::\n\n      sub\n\n   .. py:module:: n\n\n      C\n      ~\n\n      \
                      .. figure:: a.png\n\n         Two\n\n.. figure:: a.png\n\n   Three\n";
        let ctx = rinx_parser::ParseCtx::default();
        let doc = rinx_parser::parse("page.rst", source, &ctx).document;

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        let sections: Vec<String> = numbering
            .steps
            .iter()
            .map(|step| match step {
                NumberingStep::Element { sections, .. }
                | NumberingStep::Toctree { sections, .. } => {
                    let ids: Vec<&str> = sections.iter().map(SectionId::as_str).collect();
                    ids.join(">")
                }
            })
            .collect();
        assert_eq!(sections, ["a>b", "a>b", "a>b>c", "a"]);
    }

    #[test]
    fn test_a_label_above_a_heading_in_an_object_is_that_of_a_section() {
        // Given
        let source = ".. py:class:: K\n\n   .. _lab:\n\n   Usage\n   -----\n";
        let ctx = rinx_parser::ParseCtx::default();
        let doc = rinx_parser::parse("page.rst", source, &ctx).document;

        // When
        let numbering = collect_numbering(&doc, &DocumentAnchors::of(&doc.nodes));

        // Then
        assert_eq!(
            numbering.targets[&TargetName::new("lab")].subject,
            NumrefSubject::Section(id("Usage"))
        );
    }
}
