//! Turning one document's flat run of headings into the nested
//! [`DocumentOutline`] a `.. toctree::` lists sections from.
//!
//! Kept as its own document-order pass rather than an arm inside
//! [`super::document_index::index_nodes`]: nesting is inherently sequential (a
//! heading's parent is decided by the levels that came before it), so folding
//! it in would mean threading a level stack through that recursive walk for
//! this one node kind.
//!
//! Of the headings nested in other blocks, only those in the content of a
//! domain object start sections. They are kept apart from the document's own
//! ([`DocumentOutline::object_sections`]), but for a `.. py:module::`: in Sphinx
//! its content stands on the page itself, so its sections are listed like any.

use std::collections::BTreeMap;

use rinx_ast::{
    Directive, DocumentAnchors, DomainObjectBody, InlineNode, Node, PageBlock, SectionId,
    collect_toctrees, page_blocks, page_headings, title_text, walk_nodes,
};
use rinx_index::{DocumentOutline, LinkedHeading, OutlineSection, ToctreeParent, ToctreePlace};

/// Builds the outline of `nodes`, a document's top-level node list.
///
/// Section ids come from `anchors`, the document's [`DocumentAnchors`] — which
/// the renderer reads too when it emits the `id` attributes — so an outline entry and the
/// anchor it points at can never disagree, even when two headings share a
/// title.
///
/// Heading *levels* are used only for relative nesting, never as absolute
/// depths: a document that starts at `=====` and one that starts at `-----`
/// produce the same shape, and a document that skips from level 1 to level 3
/// nests the level 3 directly under the level 1 rather than inventing an empty
/// level 2. That mirrors how the parser already assigns levels from adornment
/// order rather than from a fixed character table.
///
/// When every section hangs off a single level-1 heading, that heading is the
/// document *title* rather than a section — a toctree already shows it as the
/// document's own entry — so its children are returned in its place.
#[must_use]
pub(super) fn build_document_outline(
    nodes: &[Node],
    anchors: &DocumentAnchors,
) -> DocumentAnalysis {
    let blocks = page_blocks(nodes);
    let sections = unwrap_single_title(section_tree(&blocks, anchors));
    let headings = page_headings(nodes);
    // The title was unwrapped exactly when it is no longer among the sections.
    let is_section = |id: &SectionId| sections.iter().any(|section| section.id == *id);
    let title_heading = headings
        .first()
        .filter(|heading| anchors.section(heading).is_some_and(|id| !is_section(id)));
    let lone_title = title_heading.and_then(|heading| anchors.section(heading));
    let toctree_places = toctree_places(&blocks, lone_title, anchors);
    let title = title_heading.and_then(|heading| linked_heading(heading, anchors));

    let title_section = headings
        .iter()
        .find(|heading| matches!(heading, Node::Heading { level: 1, .. }))
        .and_then(|heading| anchors.section(heading))
        .filter(|id| is_section(id))
        .cloned();
    DocumentAnalysis {
        outline: DocumentOutline {
            sections,
            title_section,
            object_sections: object_sections(nodes, anchors),
        },
        toctree_places,
        title,
    }
}

/// Where each toctree in `blocks`, a page's, stands. One inside a box is in the
/// section the box is in. `lone_title` is the title that is no section of the
/// outline.
fn toctree_places(
    blocks: &[PageBlock<'_>],
    lone_title: Option<&SectionId>,
    anchors: &DocumentAnchors,
) -> Vec<ToctreePlace> {
    let mut places = Vec::new();
    // How many sections started so far directly in each, and on the page.
    let mut started: BTreeMap<Option<&SectionId>, usize> = BTreeMap::new();
    for block in blocks {
        let mut around = block.sections.iter().rev();
        if matches!(block.node, Node::Heading { .. }) {
            around.next();
            let parent = around.next().and_then(|it| anchors.section(it));
            *started.entry(parent).or_default() += 1;
            continue;
        }
        let section = around.next().and_then(|it| anchors.section(it));
        let place = ToctreePlace {
            parent: match section {
                None => ToctreeParent::Page,
                Some(id) if lone_title == Some(id) => ToctreeParent::Title,
                Some(id) => ToctreeParent::Section(id.clone()),
            },
            sections_before: started.get(&section).copied().unwrap_or_default(),
        };
        let toctrees = collect_toctrees(std::slice::from_ref(block.node));
        places.extend(toctrees.iter().map(|_| place.clone()));
    }
    places
}

/// The sections in the content of each domain object in `nodes`, wherever it
/// stands. A module's belong to the content the module is in.
fn object_sections(nodes: &[Node], anchors: &DocumentAnchors) -> Vec<OutlineSection> {
    let mut found = Vec::new();
    walk_nodes(nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::DomainObject { object },
            ..
        } = node
            && !matches!(object, DomainObjectBody::PyModule { .. })
        {
            found.extend(section_tree(&page_blocks(object.body()), anchors));
        }
    });
    found
}

/// The sections that the headings among `blocks` start, nested as they are.
fn section_tree(blocks: &[PageBlock<'_>], anchors: &DocumentAnchors) -> Vec<OutlineSection> {
    let mut roots = Vec::new();
    for block in blocks {
        if let Node::Heading { text, .. } = block.node
            && let Some(id) = anchors.section(block.node)
        {
            let depth = block.sections.len() - 1;
            attach(outline_section(text, id), depth, &mut roots);
        }
    }
    roots
}

/// Adds `section`, which has `depth` sections around it, behind those of `roots`:
/// each of them is the last one of its level so far.
fn attach(section: OutlineSection, depth: usize, roots: &mut Vec<OutlineSection>) {
    match roots.last_mut() {
        Some(around) if depth > 0 => attach(section, depth - 1, &mut around.children),
        _ => roots.push(section),
    }
}

/// The section `id`, headed `text`, with nothing below it yet.
fn outline_section(text: &[InlineNode], id: &SectionId) -> OutlineSection {
    OutlineSection {
        title: title_text(text, id.as_str()),
        id: id.clone(),
        children: Vec::new(),
    }
}

/// `heading`, a section's, as a link reaches it.
fn linked_heading(heading: &Node, anchors: &DocumentAnchors) -> Option<LinkedHeading> {
    let Node::Heading { text, .. } = heading else {
        return None;
    };
    let id = anchors.section(heading)?.as_str();
    Some(LinkedHeading {
        id: id.to_string(),
        title: title_text(text, id),
    })
}

/// One document's structural analysis: its section outline, and where each of
/// its `.. toctree::` directives sits within it.
///
/// The two travel together because they come from one list of blocks.
pub(super) struct DocumentAnalysis {
    pub outline: DocumentOutline,
    /// Where each toctree of the document stands, in document order.
    pub toctree_places: Vec<ToctreePlace>,
    /// The lone title heading, which is no section of `outline`.
    pub title: Option<LinkedHeading>,
}

/// Replaces a lone root with its children.
///
/// A document whose headings all hang off one top heading has that heading as
/// its *title*, which a toctree already renders as the document's own entry.
/// Keeping it as a section too would show every such document twice, once
/// nested inside itself.
fn unwrap_single_title(roots: Vec<OutlineSection>) -> Vec<OutlineSection> {
    let mut roots = roots;
    if roots.len() == 1 {
        return roots.remove(0).children;
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::InlineNode;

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

    fn paragraph(text: &str) -> Node {
        Node::paragraph(vec![InlineNode::Text(text.to_string())])
    }

    /// The titles of `sections`, with each one's children in parentheses, as a
    /// compact shape assertion.
    fn shape(sections: &[OutlineSection]) -> String {
        sections
            .iter()
            .map(|section| {
                if section.children.is_empty() {
                    section.title.clone()
                } else {
                    format!("{}({})", section.title, shape(&section.children))
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn toctree_node() -> Node {
        Node::directive(rinx_ast::Directive::Toctree(rinx_ast::Toctree::default()))
    }

    /// What each toctree is in, `*` for the lone title, and how many sections
    /// there stand above it.
    fn places(analysis: &DocumentAnalysis) -> Vec<String> {
        let places = analysis.toctree_places.iter().map(|place| {
            let parent = match &place.parent {
                ToctreeParent::Page => "page",
                ToctreeParent::Title => "*",
                ToctreeParent::Section(id) => id.as_str(),
            };
            format!("{parent} {}", place.sections_before)
        });
        places.collect()
    }

    #[test]
    fn test_toctree_places_count_the_sections_above_in_the_same_parent() {
        // Given
        let nodes = [
            heading(1, "Guide"),
            heading(2, "One"),
            heading(3, "Sub"),
            heading(3, "Below"),
            toctree_node(),
            heading(2, "Two"),
            Node::SectionEnd {
                level: 1,
                block: None,
            },
            toctree_node(),
        ];
        let anchors = DocumentAnchors::of(&nodes);
        let guide = SectionId::from_title("Guide");

        // When
        let places = toctree_places(&page_blocks(&nodes), Some(&guide), &anchors);

        // Then
        let below = ToctreePlace {
            parent: ToctreeParent::Section(SectionId::from_title("Below")),
            sections_before: 0,
        };
        let last = ToctreePlace {
            parent: ToctreeParent::Title,
            sections_before: 2,
        };
        assert_eq!(places, [below, last]);
    }

    #[test]
    fn test_toctrees_outside_the_titles_are_placed_on_the_page() {
        // Given
        let lone = [toctree_node(), heading(1, "Guide"), toctree_node()];
        let several = [
            toctree_node(),
            heading(1, "One"),
            toctree_node(),
            heading(1, "Two"),
        ];
        let cases: [(&[Node], &[&str]); 3] = [
            (&lone, &["page 0", "* 0"]),
            (&several, &["page 0", "one 0"]),
            (&lone[..1], &["page 0"]),
        ];

        for (nodes, expected) in cases {
            // When
            let analysis = build_document_outline(nodes, &DocumentAnchors::of(nodes));

            // Then
            assert_eq!(places(&analysis), expected);
        }
    }

    #[test]
    fn test_toctree_before_any_section_is_placed_at_the_document_level() {
        // Given — the overwhelmingly common `index.rst` shape.
        let nodes = vec![heading(1, "Guide"), toctree_node(), heading(2, "Install")];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["* 0"]);
    }

    #[test]
    fn test_toctree_inside_a_section_is_placed_under_it() {
        // Given — Sphinx splices the entries in where the directive sits, so a
        // toctree under "Advanced" lists its documents under Advanced.
        let nodes = vec![heading(1, "Guide"), heading(2, "Advanced"), toctree_node()];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["advanced 0"]);
    }

    #[test]
    fn test_toctree_inside_a_box_is_placed_under_the_section_of_the_box() {
        // Given
        let boxed = Node::directive(rinx_ast::Directive::SeeAlso {
            body: vec![toctree_node()],
            classes: Vec::new(),
            name: None,
        });
        let nodes = vec![heading(1, "Guide"), heading(2, "Advanced"), boxed];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["advanced 0"]);
    }

    #[test]
    fn test_toctree_is_placed_under_the_innermost_enclosing_section() {
        // Given
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Advanced"),
            heading(3, "Tuning"),
            toctree_node(),
        ];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["tuning 0"]);
    }

    #[test]
    fn test_only_a_lone_title_heading_is_the_title_of_the_document() {
        // Given
        let cases = [
            (
                vec![heading(1, "My guide"), heading(2, "Install")],
                Some(("my-guide", "My guide")),
            ),
            (vec![heading(1, "One"), heading(1, "Two")], None),
            (vec![toctree_node()], None),
        ];

        for (nodes, expected) in cases {
            // When
            let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

            // Then
            let title = analysis.title.as_ref();
            assert_eq!(
                title.map(|title| (title.id.as_str(), title.title.as_str())),
                expected
            );
        }
    }

    #[test]
    fn test_linked_heading_has_the_id_and_title_of_a_section() {
        // Given
        let nodes = [paragraph("Before"), heading(2, "One"), heading(1, "Two")];
        let anchors = DocumentAnchors::of(&nodes);

        // When
        let title = linked_heading(&nodes[1], &anchors).expect("a heading");

        // Then
        assert_eq!((title.id.as_str(), title.title.as_str()), ("one", "One"));
        assert_eq!(linked_heading(&nodes[0], &anchors), None);
    }

    #[test]
    fn test_toctree_under_a_lone_title_heading_is_placed_at_the_document_level() {
        // Given — the title heading is the document, not a section of it, so a
        // toctree beneath it belongs to the document.
        let nodes = vec![heading(1, "Guide"), toctree_node()];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["* 0"]);
    }

    #[test]
    fn test_several_toctrees_are_placed_in_document_order() {
        // Given
        let nodes = vec![
            heading(1, "Guide"),
            toctree_node(),
            heading(2, "Advanced"),
            toctree_node(),
        ];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["* 0", "advanced 0"]);
    }

    #[test]
    fn test_build_document_outline_of_an_empty_document_is_empty() {
        // Given
        let nodes = vec![paragraph("Just prose.")];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert!(outline.is_empty());
    }

    #[test]
    fn test_build_document_outline_nests_a_subsection_under_its_section() {
        // Given — a title, then two sections, the second nested.
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Install"),
            heading(3, "From Source"),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then — the level-1 title is unwrapped, leaving Install as the root.
        assert_eq!(shape(&outline.sections), "Install(From Source)");
    }

    #[test]
    fn test_build_document_outline_keeps_siblings_flat() {
        // Given
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Install"),
            heading(2, "Configure"),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(shape(&outline.sections), "Install,Configure");
    }

    #[test]
    fn test_build_document_outline_closes_a_deeper_section_on_return_to_a_shallower_level() {
        // Given
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Install"),
            heading(3, "From Source"),
            heading(2, "Configure"),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then — Configure is a sibling of Install, not a child of From Source.
        assert_eq!(shape(&outline.sections), "Install(From Source),Configure");
    }

    #[test]
    fn test_build_document_outline_attaches_a_skipped_level_to_the_nearest_ancestor() {
        // Given — the document jumps from level 2 to level 4.
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Install"),
            heading(4, "Deep"),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then — no empty level-3 section is invented.
        assert_eq!(shape(&outline.sections), "Install(Deep)");
    }

    #[test]
    fn test_build_document_outline_keeps_several_top_level_headings() {
        // Given — no single title heading, so nothing is unwrapped.
        let nodes = vec![heading(1, "Part One"), heading(1, "Part Two")];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(shape(&outline.sections), "Part One,Part Two");
    }

    #[test]
    fn test_build_document_outline_records_which_section_is_the_title() {
        for (nodes, expected) in [
            // The first of several level-1 headings.
            (
                vec![
                    heading(1, "Part One"),
                    heading(2, "A"),
                    heading(1, "Part Two"),
                ],
                Some("part-one"),
            ),
            // A lone one is no section, though one below it repeats it.
            (vec![heading(1, "Guide"), heading(2, "Guide")], None),
            // No heading at all.
            (vec![paragraph("Prose.")], None),
        ] {
            // Given / When
            let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

            // Then
            let title = outline.title_section.as_ref().map(SectionId::as_str);
            assert_eq!(title, expected);
        }
    }

    /// The end of an embedded text in a section of `level`.
    fn section_end(level: u8) -> Node {
        Node::SectionEnd { level, block: None }
    }

    #[test]
    fn test_a_toctree_behind_an_embedded_text_is_in_the_section_around_it() {
        // Given
        let nodes = vec![
            heading(1, "Page"),
            heading(2, "Around"),
            heading(3, "Embedded"),
            heading(4, "Deeper"),
            section_end(2),
            toctree_node(),
            heading(3, "Below"),
            section_end(1),
            toctree_node(),
        ];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(
            shape(&analysis.outline.sections),
            "Around(Embedded(Deeper),Below)"
        );
        assert_eq!(places(&analysis), ["around 1", "* 1"]);
    }

    #[test]
    fn test_a_toctree_behind_an_embedded_text_may_be_in_no_section() {
        // Given
        let nodes = vec![
            heading(1, "Embedded"),
            section_end(0),
            toctree_node(),
            heading(1, "Page"),
        ];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(shape(&analysis.outline.sections), "Embedded,Page");
        assert_eq!(places(&analysis), ["page 1"]);
    }

    #[test]
    fn test_build_document_outline_unwraps_a_lone_title_heading() {
        // Given — the common shape: one H1 title with sections beneath it.
        let nodes = vec![heading(1, "Guide"), heading(2, "Install")];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then — the title is not repeated as a section of itself.
        assert_eq!(shape(&outline.sections), "Install");
    }

    #[test]
    fn test_build_document_outline_names_what_shows_no_text_by_its_id() {
        // Given
        let nodes = [heading(1, ""), heading(2, " ")];

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        let title = analysis.title.expect("a lone title");
        assert_eq!(title.title, title.id);
        let section = &analysis.outline.sections[0];
        assert_eq!(section.title, section.id.as_str());
    }

    #[test]
    fn test_build_document_outline_of_a_title_only_document_is_empty() {
        // Given
        let nodes = vec![heading(1, "Guide"), paragraph("Prose.")];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert!(outline.is_empty());
    }

    #[test]
    fn test_build_document_outline_uses_the_shared_section_ids() {
        // Given — two sections sharing a title, the case where an
        // independently derived id would silently collide.
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Overview"),
            heading(2, "Overview"),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then — the ids match what `DocumentAnchors` (and so the
        // renderer's `id` attributes) produced.
        let anchors = DocumentAnchors::of(&nodes);
        let expected = anchors.sections();
        assert_eq!(outline.sections[0].id, expected[&1]);
        assert_eq!(outline.sections[1].id, expected[&2]);
        assert_ne!(outline.sections[0].id, outline.sections[1].id);
    }

    #[test]
    fn test_build_document_outline_flattens_inline_markup_in_a_title() {
        // Given
        let nodes = vec![
            heading(1, "Guide"),
            Node::Heading {
                slug: None,
                name: None,
                level: 2,
                text: vec![
                    InlineNode::Text("The ".to_string()),
                    InlineNode::Emphasis(vec![InlineNode::Text("fast".to_string())]),
                    InlineNode::Text(" path".to_string()),
                ],
                block: None,
                classes: Vec::new(),
            },
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(outline.sections[0].title, "The fast path");
    }

    #[test]
    fn test_build_document_outline_flattens_a_title_reference_in_a_title() {
        // Given — ``Reading `Dune` ``
        let nodes = vec![
            heading(1, "Guide"),
            Node::Heading {
                slug: None,
                name: None,
                level: 2,
                text: vec![
                    InlineNode::Text("Reading ".to_string()),
                    InlineNode::TitleReference("Dune".to_string()),
                ],
                block: None,
                classes: Vec::new(),
            },
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(outline.sections[0].title, "Reading Dune");
    }

    #[test]
    fn test_build_document_outline_flattens_a_subscript_in_a_title() {
        // Given — `CO\ :sub:`2` levels`
        let nodes = vec![
            heading(1, "Guide"),
            Node::Heading {
                slug: None,
                name: None,
                level: 2,
                text: vec![
                    InlineNode::Text("CO".to_string()),
                    InlineNode::Script {
                        position: rinx_ast::ScriptPosition::Subscript,
                        text: "2".to_string(),
                        classes: Vec::new(),
                    },
                    InlineNode::Text(" levels".to_string()),
                ],
                block: None,
                classes: Vec::new(),
            },
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(outline.sections[0].title, "CO2 levels");
    }

    #[test]
    fn test_build_document_outline_ignores_a_heading_inside_a_directive_body() {
        // Given — reStructuredText has no section inside a directive body, so
        // this heading is ordinary content.
        let nodes = vec![
            heading(1, "Guide"),
            heading(2, "Install"),
            Node::directive(rinx_ast::Directive::SeeAlso {
                body: vec![heading(2, "Not A Section")],
                classes: Vec::new(),
                name: None,
            }),
        ];

        // When
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;

        // Then
        assert_eq!(shape(&outline.sections), "Install");
    }

    /// The outline of the page written as `source`: the titles of its sections
    /// and those in domain objects, each with what is below it in parentheses.
    fn outlines_of(source: &str) -> [String; 2] {
        fn show(sections: &[OutlineSection]) -> String {
            let shown = sections.iter().map(|section| {
                let below = show(&section.children);
                match below.as_str() {
                    "" => section.title.clone(),
                    _ => format!("{}({below})", section.title),
                }
            });
            shown.collect::<Vec<_>>().join(" ")
        }
        let ctx = rinx_parser::ParseCtx::default();
        let nodes = rinx_parser::parse("page.rst", source, &ctx).document.nodes;
        let outline = build_document_outline(&nodes, &DocumentAnchors::of(&nodes)).outline;
        [show(&outline.sections), show(&outline.object_sections)]
    }

    #[test]
    fn test_build_document_outline_keeps_the_sections_of_objects_apart() {
        // Given a class with a method, and a note with a misplaced title
        let source = "Page\n====\n\nA\n-\n\n.. py:class:: K\n\n   B\n   ~\n\n   C\n   ^\n\n   \
                      .. py:method:: m()\n\n      D\n      ^\n\n   E\n   ~\n\n.. note::\n\n   F\n   ~\n\n\
                      G\n-\n";

        // When / Then
        assert_eq!(outlines_of(source), ["A G", "B(C) E D"]);
    }

    #[test]
    fn test_build_document_outline_lists_the_sections_of_a_module() {
        // Given
        let module = ".. py:module:: m\n\n   B\n   ~\n\n   .. py:module:: n\n\n      C\n      ^\n";
        let class = ".. py:class:: K\n\n   .. py:module:: m\n\n      D\n      ~\n";

        // When / Then
        let page = format!("Page\n====\n\nA\n-\n\n{module}\nE\n-\n");
        assert_eq!(outlines_of(&page), ["A(B(C)) E", ""]);
        assert_eq!(outlines_of(module), ["C", ""], "its first is the title");
        assert_eq!(outlines_of(class), ["", "D"]);
        let before = format!("{module}\nPage\n~~~~\n\nA\n^\n");
        assert_eq!(outlines_of(&before), ["B(C) Page(A)", ""]);
    }

    #[test]
    fn test_a_toctree_in_a_module_is_in_the_modules_section() {
        // Given a toctree below the title of the page, one in a section of the
        // module and one behind it
        let toctree = |indent: &str| format!("{indent}.. toctree::\n\n{indent}   sub\n\n");
        let source = format!(
            ".. py:module:: m\n\n   Title\n   =====\n\n{}   B\n   -\n\n{}{}",
            toctree("   "),
            toctree("   "),
            toctree("")
        );
        let ctx = rinx_parser::ParseCtx::default();
        let nodes = rinx_parser::parse("page.rst", &source, &ctx).document.nodes;

        // When
        let analysis = build_document_outline(&nodes, &DocumentAnchors::of(&nodes));

        // Then
        assert_eq!(places(&analysis), ["* 0", "b 0", "page 1"]);
        assert_eq!(
            analysis.title.map(|title| title.title).as_deref(),
            Some("Title")
        );
    }
}
