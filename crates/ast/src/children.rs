//! The lists a node holds directly — the one-level step every recursive walk
//! over the document tree is built from.
//!
//! Two walkers with one reach: [`for_each_child`] for the phases that read a
//! document, and [`for_each_child_mut`] for the parser's passes that rewrite
//! one in place (numbering `.. index::` anchors). Both are generated from one
//! body by [`child_walker`], so the two cannot disagree about which lists
//! exist — an `.. index::` the parser numbers is exactly one the analyzer
//! indexes.
//!
//! # Exhaustiveness
//!
//! The generated `match`es list every [`Node`] and [`Directive`] variant
//! explicitly, with no `_` arm. That is the point: a future variant that
//! carries child nodes becomes a compile error here rather than a silently
//! unvisited subtree, in every walk built on these at once.

use crate::directive::Directive;
use crate::inline_node::InlineNode;
use crate::line_block::LineBlockItem;
use crate::node::Node;
use crate::table::TableRow;

/// One list a node holds directly — see [`for_each_child`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child<'a> {
    /// Inline content: a paragraph, a heading's text, a definition term, one
    /// line of a line block, a caption.
    Inline(&'a [InlineNode]),
    /// Block-level content: a list item, a directive body, a table cell.
    Nodes(&'a [Node]),
}

/// One list a node holds directly, passed mutably — see
/// [`for_each_child_mut`].
#[derive(Debug, PartialEq, Eq)]
pub enum ChildMut<'a> {
    /// Inline content, as [`Child::Inline`].
    Inline(&'a mut [InlineNode]),
    /// Block-level content, as [`Child::Nodes`].
    Nodes(&'a mut Vec<Node>),
}

/// Declares one child walker, taking its nodes by `&` or, with a trailing
/// `mut`, by `&mut`. `$child` names the list type passed, and `$body` the
/// matching domain-object-body accessor.
macro_rules! child_walker {
    (
        $(#[$meta:meta])*
        $walk:ident, $line_block:ident, $rows:ident, $directive:ident, $optional:ident, $child:ident, $body:ident
        $(, $m:tt)?
    ) => {
        $(#[$meta])*
        pub fn $walk<'a>(node: &'a $($m)? Node, visit: &mut impl FnMut($child<'a>)) {
            match node {
                Node::Heading { text, .. } => visit($child::Inline(text)),
                Node::Paragraph {
                    content: inlines, ..
                } => visit($child::Inline(inlines)),
                Node::Directive { directive, .. } => $directive(directive, visit),
                Node::BulletList { items, .. } | Node::EnumeratedList { items, .. } => {
                    for item in items {
                        visit($child::Nodes(& $($m)? item.nodes));
                    }
                }
                Node::DefinitionList { items, .. } => {
                    for item in items {
                        visit($child::Inline(& $($m)? item.term));
                        visit($child::Nodes(& $($m)? item.definition));
                        for definition in & $($m)? item.further_definitions {
                            visit($child::Nodes(definition));
                        }
                    }
                }
                Node::OptionList { items } => {
                    for item in items {
                        visit($child::Nodes(& $($m)? item.description));
                    }
                }
                Node::Table {
                    header_rows,
                    body_rows,
                    ..
                } => {
                    $rows(header_rows, visit);
                    $rows(body_rows, visit);
                }
                Node::BlockQuote {
                    content,
                    attribution,
                    ..
                } => {
                    visit($child::Nodes(content));
                    $optional(attribution, visit);
                }
                // A line block's nesting is expressed through `LineBlockItem`,
                // not `Node`: each line is one inline list.
                Node::LineBlock { items, .. } => $line_block(items, visit),
                // Leaf nodes: a target's URI, a literal/doctest block's
                // verbatim text, and a comment/transition hold no list at all.
                Node::Target { .. }
                | Node::AnonymousTarget { .. }
                | Node::LiteralBlock { .. }
                | Node::DoctestBlock { .. }
                | Node::RawHtml { .. }
                | Node::Comment
                | Node::SectionEnd { .. }
                | Node::Transition { .. } => {}
            }
        }

        /// Passes every line of a line block, nested ones included, to `visit`.
        fn $line_block<'a>(
            items: &'a $($m)? [LineBlockItem],
            visit: &mut impl FnMut($child<'a>),
        ) {
            for item in items {
                match item {
                    LineBlockItem::Line(inlines) => visit($child::Inline(inlines)),
                    LineBlockItem::Nested(nested) => $line_block(nested, visit),
                }
            }
        }

        /// Passes a caption, title or attribution to `visit`, if there is one.
        fn $optional<'a>(
            text: impl IntoIterator<Item = &'a $($m)? Vec<InlineNode>>,
            visit: &mut impl FnMut($child<'a>),
        ) {
            for text in text {
                visit($child::Inline(text));
            }
        }

        /// Passes the content of every cell of `rows` to `visit`.
        fn $rows<'a>(rows: &'a $($m)? [TableRow], visit: &mut impl FnMut($child<'a>)) {
            for row in rows {
                for cell in & $($m)? row.cells {
                    visit($child::Nodes(& $($m)? cell.content));
                }
            }
        }

        /// The lists a [`Directive`] holds directly.
        ///
        /// Split out from the node walker so both matches stay exhaustive and
        /// readable; the directive arm of `Node` is by far the most
        /// branch-heavy.
        fn $directive<'a>(directive: &'a $($m)? Directive, visit: &mut impl FnMut($child<'a>)) {
            match directive {
                Directive::Admonition { title, body, .. } => {
                    $optional(title, visit);
                    visit($child::Nodes(body));
                }
                Directive::VersionChange { body, .. }
                | Directive::Container { body, .. }
                // A section that reached this walker was written outside any
                // entity, so it never got folded into one. Its body is still
                // ordinary content.
                | Directive::EntitySection { body, .. }
                | Directive::SeeAlso { body, .. } => visit($child::Nodes(body)),
                // Both halves carry markup: the title is inline-parsed, and the
                // body is ordinary block content.
                Directive::Dropdown(dropdown) => {
                    visit($child::Inline(& $($m)? dropdown.title));
                    visit($child::Nodes(& $($m)? dropdown.body));
                }
                // The source shown is verbatim text; the content it was read
                // from is parsed into the body.
                Directive::RstExample(example) => {
                    $optional(& $($m)? example.code.caption, visit);
                    $optional(& $($m)? example.output_prefix, visit);
                    visit($child::Nodes(& $($m)? example.body));
                }
                Directive::MarkupExample(example) => {
                    $optional(& $($m)? example.caption, visit);
                    $optional(& $($m)? example.output_prefix, visit);
                    if let Some(body) = & $($m)? example.body {
                        visit($child::Nodes(body));
                    }
                }
                // Its body is ordinary content, exactly as a dropdown's is — a
                // target or entity written in the justification belongs to
                // this document.
                Directive::EntityUpdate(update) => visit($child::Nodes(& $($m)? update.body)),
                Directive::Grid(grid) => visit($child::Nodes(& $($m)? grid.body)),
                Directive::GridItem(item) => visit($child::Nodes(& $($m)? item.body)),
                // Verbatim text or generated content below a caption or title
                // that is inline markup.
                Directive::CodeBlock(block) => {
                    $optional(& $($m)? block.caption, visit);
                }
                Directive::Uml(uml) => {
                    $optional(& $($m)? uml.caption, visit);
                }
                Directive::Contents(contents) => {
                    $optional(& $($m)? contents.title, visit);
                }
                // Inline markup only: a button's content is its label, not a
                // body.
                Directive::ButtonLink(button) => visit($child::Inline(& $($m)? button.label)),
                Directive::Rubric(rubric) => visit($child::Inline(& $($m)? rubric.title)),
                Directive::Glossary { entries, .. } => {
                    for entry in entries {
                        for term in & $($m)? entry.terms {
                            visit($child::Inline(& $($m)? term.text));
                        }
                        visit($child::Nodes(& $($m)? entry.definition));
                    }
                }
                Directive::DataTable { title, rows, .. } => {
                    $optional(title, visit);
                    $rows(rows, visit);
                }
                Directive::Table {
                    title,
                    header_rows,
                    body_rows,
                    ..
                } => {
                    $optional(title, visit);
                    $rows(header_rows, visit);
                    $rows(body_rows, visit);
                }
                Directive::DomainObject { object: body, .. } => {
                    visit($child::Nodes(body.$body()));
                }
                // Every section's prose is ordinary body content — a target, a
                // nested directive or even another entity inside a
                // `.. verification-criteria::` must be reached, or it would be
                // invisible to indexing. Attribute values are deliberately not
                // passed: they are typed values validated against the schema,
                // not inline markup.
                Directive::Entity(entity) => {
                    for section in & $($m)? entity.sections {
                        visit($child::Nodes(& $($m)? section.body));
                    }
                }
                // A figure's caption is inline markup, and its legend is
                // ordinary body content that may hold anything, including
                // another image.
                Directive::Figure(figure) => {
                    $optional(& $($m)? figure.caption, visit);
                    visit($child::Nodes(& $($m)? figure.legend));
                }
                // Directives holding no list. A doctest block's body is
                // verbatim text, and a math block's is verbatim LaTeX. A `.. highlight::` has no body
                // at all, and an `.. image::`'s `:alt:` and a toctree's caption
                // and entry titles are plain strings, not inline-parsed. A substitution
                // definition's `replace` content was spliced into every
                // reference by the parser, so it is not read where it is
                // defined. An entity table's rows are not content of this
                // document either: they are resolved from the project index
                // while rendering, and neither are a flowchart's nodes and
                // edges or a chart's wedges and bars, which are generated
                // from that same index.
                Directive::EntityTable(_)
                | Directive::EntityFlow(_)
                | Directive::EntitySequence(_)
                | Directive::EntityPie(_)
                | Directive::EntityBar(_)
                | Directive::Image(_)
                | Directive::DocTest(_)
                | Directive::Highlight { .. }
                | Directive::Math { .. }
                | Directive::Toctree { .. }
                | Directive::Sectnum(_)
                | Directive::Index { .. }
                | Directive::PyCurrentModule { .. }
                | Directive::CNamespace { .. }
                | Directive::CNamespacePush { .. }
                | Directive::CNamespacePop
                | Directive::StdProgram { .. }
                | Directive::SubstitutionDefinition(_)
                | Directive::Unknown { .. }
                | Directive::Malformed { .. }
                | Directive::RefusedSource { .. } => {}
            }
        }
    };
}

child_walker!(
    /// Passes every list `node` holds *directly* to `visit`, inline and
    /// block-level alike, in document order — without descending into them.
    ///
    /// The one-level step the recursive walks are built from:
    /// [`crate::walk_nodes`] and the analyzer's indexing recurse into the
    /// [`Child::Nodes`], and a walk that keeps state across the document
    /// (`rinx_scope`'s `DocumentScopes`) recurses into those and reads the
    /// [`Child::Inline`] in between, so a scope change written in a block
    /// quote's content applies to its attribution, as it is read.
    for_each_child,
    for_each_line,
    for_each_cell,
    for_each_directive_child,
    for_optional_text,
    Child,
    body
);

child_walker!(
    /// [`for_each_child`], passing each list mutably so a parser pass can
    /// rewrite what every container holds in place.
    for_each_child_mut,
    for_each_line_mut,
    for_each_cell_mut,
    for_each_directive_child_mut,
    for_optional_text_mut,
    ChildMut,
    body_mut,
    mut
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition_list_item::DefinitionListItem;
    use crate::domain_object_body::DomainObjectBody;

    /// What `for_each_child` passes for `node`: each inline list's text, and
    /// each node list's length.
    fn children_of(node: &Node) -> Vec<String> {
        let mut seen = Vec::new();
        for_each_child(node, &mut |child| match child {
            Child::Inline(inlines) => seen.push(crate::inline_plain_text(inlines)),
            Child::Nodes(nodes) => seen.push(format!("{} nodes", nodes.len())),
        });
        seen
    }

    fn text(value: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(value.to_string())]
    }

    #[test]
    fn test_for_each_child_passes_a_block_quote_content_before_its_attribution() {
        // Given
        let node = Node::BlockQuote {
            content: vec![Node::Transition { block: None }, Node::Comment],
            attribution: Some(text("author")),
            block: None,
            classes: Vec::new(),
        };

        // When / Then — in the order a reader meets them
        assert_eq!(children_of(&node), ["2 nodes", "author"]);
    }

    #[test]
    fn test_for_each_child_passes_every_term_of_a_glossary_entry_before_its_definition() {
        // Given
        let node = Node::directive(Directive::Glossary {
            entries: vec![crate::glossary_entry::GlossaryEntry {
                terms: ["first", "second"]
                    .map(crate::glossary_entry::GlossaryTerm::unplaced)
                    .into(),
                definition: vec![Node::Transition { block: None }],
            }],
            sorted: false,
        });

        // When / Then
        assert_eq!(children_of(&node), ["first", "second", "1 nodes"]);
    }

    #[test]
    fn test_for_each_child_interleaves_each_definition_term_with_its_definition() {
        // Given
        let node = Node::DefinitionList {
            classes: Vec::new(),
            items: vec![
                DefinitionListItem {
                    further_definitions: Vec::new(),
                    term: text("first"),
                    definition: vec![Node::Transition { block: None }],
                    block: None,
                },
                DefinitionListItem {
                    further_definitions: Vec::new(),
                    term: text("second"),
                    definition: vec![],
                    block: None,
                },
            ],
        };

        // When / Then
        assert_eq!(
            children_of(&node),
            ["first", "1 nodes", "second", "0 nodes"]
        );
    }

    #[test]
    fn test_for_each_child_passes_every_line_of_a_nested_line_block() {
        // Given
        let node = Node::LineBlock {
            items: vec![
                LineBlockItem::Line(text("outer")),
                LineBlockItem::Nested(vec![LineBlockItem::Line(text("inner"))]),
            ],
            block: None,
        };

        // When / Then
        assert_eq!(children_of(&node), ["outer", "inner"]);
    }

    #[test]
    fn test_for_each_child_passes_a_paragraph_and_nothing_for_a_leaf() {
        // Given
        let paragraph = Node::paragraph(text("prose"));

        // When / Then
        assert_eq!(children_of(&paragraph), ["prose"]);
        assert!(children_of(&Node::Transition { block: None }).is_empty());
    }

    #[test]
    fn test_for_each_child_passes_a_domain_object_body() {
        // Given
        let node = Node::directive(Directive::DomainObject {
            object: DomainObjectBody::PyModule {
                name: "pkg".to_string(),
                options: crate::module_options::ModuleOptions::default(),
                body: vec![Node::Transition { block: None }],
            },
        });

        // When / Then
        assert_eq!(children_of(&node), ["1 nodes"]);
    }

    #[test]
    fn test_for_each_child_passes_a_title_before_what_it_titles() {
        // Given an admonition, a diagram and a table of contents with a title
        let admonition = Node::directive(Directive::Admonition {
            kind: crate::AdmonitionKind::Admonition,
            title: Some(text("title")),
            collapsible: None,
            body: vec![Node::Comment],
            classes: Vec::new(),
            name: None,
        });
        let mut uml = crate::Uml::new(crate::UmlSource::PlantUml, "A -> B".to_string());
        uml.caption = Some(text("caption"));
        let contents = Node::directive(Directive::Contents(crate::Contents {
            title: Some(text("contents")),
            ..crate::Contents::default()
        }));

        // When / Then
        assert_eq!(children_of(&admonition), ["title", "1 nodes"]);
        assert_eq!(
            children_of(&Node::directive(Directive::Uml(Box::new(uml)))),
            ["caption"]
        );
        assert_eq!(children_of(&contents), ["contents"]);
    }

    #[test]
    fn test_for_each_child_mut_passes_the_lists_for_each_child_passes() {
        // Given — a node holding both an inline list and a node list
        let mut node = Node::BlockQuote {
            content: vec![Node::Comment],
            attribution: Some(text("author")),
            block: None,
            classes: Vec::new(),
        };
        let expected = children_of(&node);

        // When
        let mut seen = Vec::new();
        for_each_child_mut(&mut node, &mut |child| match child {
            ChildMut::Inline(inlines) => seen.push(crate::inline_plain_text(inlines)),
            ChildMut::Nodes(nodes) => seen.push(format!("{} nodes", nodes.len())),
        });

        // Then
        assert_eq!(seen, expected);
    }

    #[test]
    fn test_for_each_child_mut_lets_a_pass_rewrite_a_glossary_definition() {
        // Given
        let mut node = Node::directive(Directive::Glossary {
            entries: vec![crate::glossary_entry::GlossaryEntry {
                terms: vec![crate::glossary_entry::GlossaryTerm::unplaced("term")],
                definition: vec![Node::Comment],
            }],
            sorted: false,
        });

        // When
        for_each_child_mut(&mut node, &mut |child| {
            if let ChildMut::Nodes(nodes) = child {
                nodes[0] = Node::Transition { block: None };
            }
        });

        // Then
        let Node::Directive {
            directive: Directive::Glossary { entries, .. },
            ..
        } = &node
        else {
            panic!("Expected a glossary");
        };
        assert_eq!(
            entries[0].definition,
            vec![Node::Transition { block: None }]
        );
    }
}
