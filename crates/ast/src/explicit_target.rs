//! The explicit targets a document defines, and which of their names it
//! defines more than once.
//!
//! docutils keeps every explicit target of a document in one namespace: a
//! `.. _label:`, an inline `` _`text` ``, a directive's `:name:`, an external
//! or alias target (`.. _name: destination`) and the text of an embedded
//! `` `text <destination>`_ ``. Sphinx adds an entity's id, which `:ref:`
//! reaches as it reaches a label. Several phases ask about that namespace —
//! the parser reports a name written twice, the analyzer indexes the
//! document's labels, the renderer resolves a `name_` — so the one list of
//! what counts as an explicit target, and the one rule for when a name is
//! defined twice, live here (`docs/decisions/039-duplicate-definitions.md`).

use std::collections::BTreeMap;

use crate::block_id::BlockId;
use crate::chained_targets::ChainedTargets;
use crate::children::{Child, for_each_child};
use crate::directive::Directive;
use crate::inline_children::inline_nodes;
use crate::inline_node::{InlineNode, inline_plain_text};
use crate::link_destination::{HyperlinkTarget, LinkDestination};
use crate::named::{NameId, Named};
use crate::node::Node;
use crate::source_map::SourceMap;
use crate::span::Span;
use crate::target_name::TargetName;
use crate::visit::walk_nodes;

/// One explicit target a document defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplicitTarget<'a> {
    /// The name, normalized as a reference to it is.
    pub name: TargetName,
    /// What the name stands for.
    pub kind: ExplicitTargetKind<'a>,
    /// Where the name's own characters were written, when the parser placed
    /// them.
    pub written: Option<NameId>,
    /// Where the construct defining it was written.
    pub site: TargetSite,
}

/// What an [`ExplicitTarget`]'s name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplicitTargetKind<'a> {
    /// A place in the document — a `.. _label:` labelling what follows, or
    /// the directive a `:name:` is written on.
    Internal,
    /// The text of an `` _`text` ``, which is the place it names.
    Inline,
    /// An entity, whose id is a `:ref:` target too.
    Entity,
    /// Where the target written directly below leads: a `.. _label:` above a
    /// target with this destination ([`ChainedTargets`]).
    Chained(&'a LinkDestination),
    /// Wherever `destination` leads: a URI or another target's name, written
    /// as `.. _name: destination` or as an embedded
    /// `` `name <destination>`_ ``.
    Destination(&'a LinkDestination),
}

/// Where the construct defining an [`ExplicitTarget`] was written: the lines
/// of its block, as the parse's [`SourceMap`] records them, or a span the
/// document itself carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSite {
    Block(Option<BlockId>),
    Span(Option<Span>),
}

impl<'a> ExplicitTarget<'a> {
    /// The destination the name stands for, written with it or with the
    /// target it is chained to — `None` for a place in the document.
    #[must_use]
    pub fn destination(&self) -> Option<&'a LinkDestination> {
        match self.kind {
            ExplicitTargetKind::Chained(destination)
            | ExplicitTargetKind::Destination(destination) => Some(destination),
            ExplicitTargetKind::Internal
            | ExplicitTargetKind::Inline
            | ExplicitTargetKind::Entity => None,
        }
    }

    /// Where the target is defined: its construct's lines, else — for a
    /// construct the parser gave no position of its own — where its name was
    /// written. `None` without a `source_map` for what only one places.
    #[must_use]
    pub fn definition_span(&self, source_map: Option<&SourceMap>) -> Option<Span> {
        let construct = match self.site {
            TargetSite::Block(block) => source_map
                .zip(block)
                .and_then(|(map, id)| map.block_lines(id)),
            TargetSite::Span(span) => span,
        };
        construct.or_else(|| self.name_span(source_map))
    }

    /// Where the name's own characters were written.
    #[must_use]
    pub fn name_span(&self, source_map: Option<&SourceMap>) -> Option<Span> {
        source_map
            .zip(self.written)
            .and_then(|(map, id)| map.name_span(id))
    }
}

/// Every explicit target written in `nodes`, a whole document's, nested ones
/// included: those of each block in document order, then the inline targets
/// and embedded references of its inline content.
#[must_use]
pub fn explicit_targets(nodes: &[Node]) -> Vec<ExplicitTarget<'_>> {
    explicit_targets_among(nodes, &ChainedTargets::of(nodes))
}

/// [`explicit_targets`] of a document whose chained targets are `chained`.
fn explicit_targets_among<'a>(
    nodes: &'a [Node],
    chained: &ChainedTargets<'a>,
) -> Vec<ExplicitTarget<'a>> {
    let mut targets = Vec::new();
    walk_nodes(nodes, &mut |node| {
        targets_of_node(node, chained, &mut targets);
    });
    targets
}

/// Adds the explicit targets `node` defines itself or in its inline content,
/// but not those of the blocks in it, to `targets`.
pub(crate) fn targets_of_node<'a>(
    node: &'a Node,
    chained: &ChainedTargets<'a>,
    targets: &mut Vec<ExplicitTarget<'a>>,
) {
    block_targets(node, chained, targets);
    for_each_child(node, &mut |child| {
        if let Child::Inline(inlines) = child {
            inline_targets(inlines, targets);
        }
    });
}

/// The names `targets` define more than once, each with all its definitions
/// in the order given.
///
/// A name defined twice stands for neither definition, unless both lead to
/// the same destination — docutils lets `.. _python: https://python.org` be
/// repeated, and an embedded `` `Python <https://python.org>`_ `` be written
/// twice. A target chained to that destination is no repetition: docutils
/// compares the names before it hands them on. Two entities sharing an id are left out: that clash is the entity
/// family's, not the target namespace's.
#[must_use]
pub fn duplicate_explicit_targets<'t, 'a>(
    targets: &'t [ExplicitTarget<'a>],
) -> BTreeMap<&'t TargetName, Vec<&'t ExplicitTarget<'a>>> {
    let mut by_name: BTreeMap<&TargetName, Vec<&ExplicitTarget<'a>>> = BTreeMap::new();
    for target in targets {
        by_name.entry(&target.name).or_default().push(target);
    }
    by_name.retain(|_, definitions| defines_twice(definitions));
    by_name
}

/// Whether `definitions` of one name give it more than one meaning.
fn defines_twice(definitions: &[&ExplicitTarget<'_>]) -> bool {
    let Some((first, rest)) = definitions.split_first() else {
        return false;
    };
    rest.iter().any(|other| match (first.kind, other.kind) {
        (ExplicitTargetKind::Destination(a), ExplicitTargetKind::Destination(b)) => a != b,
        (ExplicitTargetKind::Entity, ExplicitTargetKind::Entity) => false,
        _ => true,
    })
}

/// The explicit target `node` itself defines, if any — not its children's.
fn block_targets<'a>(
    node: &'a Node,
    chained: &ChainedTargets<'a>,
    targets: &mut Vec<ExplicitTarget<'a>>,
) {
    match node {
        Node::Target {
            name,
            destination,
            block,
        } => targets.push(ExplicitTarget {
            name: name.value().clone(),
            kind: match (destination, chained.destination_of(node)) {
                (Some(destination), _) => ExplicitTargetKind::Destination(destination),
                (None, Some(destination)) => ExplicitTargetKind::Chained(destination),
                (None, None) => ExplicitTargetKind::Internal,
            },
            written: name.id(),
            site: TargetSite::Block(*block),
        }),
        Node::Directive { directive, block } => {
            directive_target(directive, *block, targets);
        }
        Node::Heading { .. }
        | Node::SectionEnd { .. }
        | Node::Paragraph { .. }
        | Node::AnonymousTarget { .. }
        | Node::BulletList { .. }
        | Node::EnumeratedList { .. }
        | Node::DefinitionList { .. }
        | Node::OptionList { .. }
        | Node::Table { .. }
        | Node::BlockQuote { .. }
        | Node::LineBlock { .. }
        | Node::LiteralBlock { .. }
        | Node::DoctestBlock { .. }
        | Node::RawHtml { .. }
        | Node::Comment
        | Node::Transition { .. } => {}
    }
}

/// The target a directive written over `block` defines: its `:name:`, or an
/// entity's id.
///
/// Exhaustive, so a directive gaining a `:name:` is a compile error here
/// rather than a name no phase knows it defines.
fn directive_target<'a>(
    directive: &'a Directive,
    block: Option<BlockId>,
    targets: &mut Vec<ExplicitTarget<'a>>,
) {
    let (name, site) = match directive {
        Directive::Entity(entity) => {
            targets.push(ExplicitTarget {
                name: TargetName::new(entity.id.value().as_str()),
                kind: ExplicitTargetKind::Entity,
                written: entity.id.id(),
                site: TargetSite::Span(entity.span),
            });
            return;
        }
        Directive::Toctree(toctree) => (toctree.options.name.as_ref(), TargetSite::Span(None)),
        Directive::Contents(contents) => (contents.options.name.as_ref(), TargetSite::Span(None)),
        Directive::DataTable { name, .. }
        | Directive::Table { name, .. }
        | Directive::Admonition { name, .. }
        | Directive::SeeAlso { name, .. }
        // Not its `:label:`, an equation's, in a namespace of its own.
        | Directive::Math { name, .. } => (name.as_ref(), TargetSite::Block(block)),
        // Not `code.span`: that is the first line of code, where a
        // highlighting failure is reported, while the label is the
        // directive's.
        Directive::CodeBlock(code) => (code.name.as_ref(), TargetSite::Block(block)),
        Directive::Image(image) => (image.name.as_ref(), TargetSite::Span(image.span)),
        Directive::Figure(figure) => (
            figure.image.name.as_ref(),
            TargetSite::Span(figure.image.span),
        ),
        Directive::EntityTable(table) => (table.name.as_ref(), TargetSite::Span(table.span)),
        Directive::EntityFlow(flow) => (flow.name.as_ref(), TargetSite::Span(flow.span)),
        Directive::EntitySequence(sequence) => {
            (sequence.name.as_ref(), TargetSite::Span(sequence.span))
        }
        Directive::EntityPie(pie) => (pie.name.as_ref(), TargetSite::Span(pie.span)),
        Directive::EntityBar(bar) => (bar.name.as_ref(), TargetSite::Span(bar.span)),
        Directive::Uml(uml) => (uml.name.as_ref(), TargetSite::Span(uml.span)),
        Directive::Dropdown(dropdown) => (dropdown.name.as_ref(), TargetSite::Span(dropdown.span)),
        Directive::RstExample(example) => (example.name.as_ref(), TargetSite::Span(example.span)),
        Directive::MarkupExample(example) => {
            (example.name.as_ref(), TargetSite::Span(example.span))
        }
        Directive::Rubric(rubric) => (rubric.name.as_ref(), TargetSite::Span(rubric.span)),
        Directive::VersionChange { .. }
        | Directive::EntitySection { .. }
        | Directive::Container { .. }
        | Directive::EntityUpdate(_)
        | Directive::Grid(_)
        | Directive::GridItem(_)
        | Directive::ButtonLink(_)
        | Directive::Glossary { .. }
        | Directive::DomainObject { .. }
        | Directive::DocTest(_)
        | Directive::Highlight { .. }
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
        | Directive::RefusedSource { .. } => return,
    };
    if let Some(name) = name {
        targets.push(internal(name, site));
    }
}

/// The internal target `name` defines, written at `site`.
fn internal(name: &Named<TargetName>, site: TargetSite) -> ExplicitTarget<'_> {
    ExplicitTarget {
        name: name.value().clone(),
        kind: ExplicitTargetKind::Internal,
        written: name.id(),
        site,
    }
}

/// The targets `inlines` define: each `` _`text` ``, and the text of each
/// embedded `` `text <destination>`_ ``, which docutils makes a target too.
fn inline_targets<'a>(inlines: &'a [InlineNode], targets: &mut Vec<ExplicitTarget<'a>>) {
    for inline in inline_nodes(inlines) {
        match inline {
            InlineNode::InternalTarget { name, .. } => targets.push(ExplicitTarget {
                kind: ExplicitTargetKind::Inline,
                ..internal(name, TargetSite::Span(None))
            }),
            InlineNode::Hyperlink {
                text,
                target: HyperlinkTarget::Embedded { name, destination },
                span,
            } => targets.push(ExplicitTarget {
                name: name
                    .clone()
                    .unwrap_or_else(|| TargetName::new(&inline_plain_text(text))),
                kind: ExplicitTargetKind::Destination(destination),
                written: None,
                site: TargetSite::Span(*span),
            }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::entity::{EntityBody, EntityId};
    use crate::list_item::ListItem;

    fn label(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    fn external(name: &str, uri: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: Some(LinkDestination::Uri(uri.to_string())),
            block: None,
        }
    }

    fn named_table(name: &str) -> Node {
        Node::directive(Directive::Table {
            title: None,
            widths: None,
            width: None,
            align: None,
            classes: Vec::new(),
            name: Some(TargetName::new(name).into()),
            header_rows: Vec::new(),
            body_rows: Vec::new(),
        })
    }

    #[test]
    fn test_explicit_targets_holds_the_name_of_an_equation_and_not_its_label() {
        // Given
        let nodes = [Node::directive(Directive::Math {
            parts: Vec::new(),
            label: Some(TargetName::new("label").into()),
            name: Some(TargetName::new("name").into()),
            nowrap: false,
            is_numbered: false,
            classes: Vec::new(),
            span: None,
        })];

        // When
        let targets = explicit_targets(&nodes);

        // Then
        let names: Vec<_> = targets.iter().map(|target| target.name.as_str()).collect();
        assert_eq!(names, ["name"]);
    }

    fn entity(id: &str) -> Node {
        Node::directive(Directive::Entity(Box::new(EntityBody {
            type_name: "req".to_string(),
            id: EntityId::new(id).unwrap().into(),
            attributes: BTreeMap::new(),
            relations: BTreeMap::new(),
            sections: Vec::new(),
            span: None,
            relation_spans: BTreeMap::new(),
        })))
    }

    fn embedded(text: &str, uri: &str) -> Node {
        Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text(text.to_string())],
            target: HyperlinkTarget::embedded(LinkDestination::Uri(uri.to_string())),
            span: None,
        }])
    }

    /// A span on `line`, from `column` to the line's end.
    fn at(line: u32, column: u32) -> Span {
        Span::new(
            crate::span::Position::new(line, column),
            crate::span::Position::new(line, 40),
        )
    }

    /// The names `nodes` define more than once.
    fn duplicated(nodes: &[Node]) -> Vec<String> {
        let targets = explicit_targets(nodes);
        duplicate_explicit_targets(&targets)
            .keys()
            .map(|name| name.as_str().to_string())
            .collect()
    }

    #[test]
    fn test_explicit_targets_lists_every_kind_nested_ones_included() {
        // Given
        let nodes = vec![
            label("intro"),
            external("python", "https://python.org"),
            named_table("results"),
            entity("REQ_1"),
            Node::BulletList {
                bullet: '-',
                items: vec![ListItem {
                    checkbox: None,
                    nodes: vec![embedded("Guide", "https://guide.example")],
                    block: None,
                }],
                classes: Vec::new(),
            },
        ];

        // When
        let targets = explicit_targets(&nodes);

        // Then
        let listed: Vec<(&str, bool)> = targets
            .iter()
            .map(|target| {
                (
                    target.name.as_str(),
                    matches!(target.kind, ExplicitTargetKind::Destination(_)),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("intro", false),
                ("python", true),
                ("results", false),
                ("req_1", false),
                ("guide", true),
            ]
        );
        assert_eq!(targets[3].kind, ExplicitTargetKind::Entity);
    }

    #[test]
    fn test_duplicate_explicit_targets_finds_a_label_written_twice() {
        // When / Then
        assert_eq!(duplicated(&[label("a"), label("A")]), ["a"]);
    }

    #[test]
    fn test_duplicate_explicit_targets_finds_a_label_and_a_name_alike() {
        // When / Then
        assert_eq!(duplicated(&[label("a"), named_table("a")]), ["a"]);
        assert_eq!(duplicated(&[entity("A"), label("a")]), ["a"]);
    }

    #[test]
    fn test_duplicate_explicit_targets_finds_one_name_given_two_destinations() {
        // When / Then
        assert_eq!(
            duplicated(&[external("a", "https://one"), embedded("a", "https://two")]),
            ["a"]
        );
        assert_eq!(
            duplicated(&[external("a", "https://one"), label("a")]),
            ["a"]
        );
    }

    #[test]
    fn test_duplicate_explicit_targets_allows_one_destination_repeated() {
        // When / Then
        assert!(
            duplicated(&[external("a", "https://one"), embedded("a", "https://one")]).is_empty()
        );
        assert!(
            duplicated(&[embedded("a", "https://one"), embedded("a", "https://one")]).is_empty()
        );
    }

    #[test]
    fn test_explicit_targets_chains_a_label_to_the_destination_below() {
        // Given
        let nodes = [label("a"), external("b", "https://b"), label("c")];

        // When
        let targets = explicit_targets(&nodes);

        // Then
        let destination = LinkDestination::Uri("https://b".to_string());
        assert_eq!(targets[0].kind, ExplicitTargetKind::Chained(&destination));
        assert_eq!(targets[0].destination(), Some(&destination));
        assert_eq!(targets[1].destination(), Some(&destination));
        assert_eq!(targets[2].kind, ExplicitTargetKind::Internal);
        assert_eq!(targets[2].destination(), None);
    }

    #[test]
    fn test_duplicate_explicit_targets_finds_a_chained_name_given_its_url_again() {
        // Given — as docutils, which compares the two before chaining `a`
        let nodes = [
            label("a"),
            external("b", "https://one"),
            external("a", "https://one"),
        ];

        // When / Then
        assert_eq!(duplicated(&nodes), ["a"]);
    }

    #[test]
    fn test_duplicate_explicit_targets_leaves_two_entities_to_their_own_family() {
        // When / Then
        assert!(duplicated(&[entity("REQ_1"), entity("REQ_1")]).is_empty());
        assert_eq!(
            duplicated(&[entity("REQ_1"), entity("REQ_1"), label("req_1")]),
            ["req_1"]
        );
    }

    #[test]
    fn test_duplicate_explicit_targets_keeps_every_definition_in_order() {
        // Given
        let nodes = [label("a"), named_table("b"), named_table("a")];
        let targets = explicit_targets(&nodes);

        // When
        let duplicates = duplicate_explicit_targets(&targets);

        // Then
        let definitions = &duplicates[&TargetName::new("a")];
        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].site, TargetSite::Block(None));
        assert_eq!(definitions[1], &targets[2]);
    }

    #[test]
    fn test_explicit_targets_sites_a_code_block_s_name_at_its_marker() {
        // Given — a named code block placed at its marker, whose own span is
        // its first line of code
        let mut source_map = SourceMap::default();
        let marker = source_map.record_block_lines(at(3, 1));
        let code = crate::CodeBlock {
            source: crate::CodeBlockSource::CodeBlock,
            language: crate::CodeLanguage::Inherit,
            content: "print()".to_string(),
            caption: None,
            name: Some(TargetName::new("listing").into()),
            classes: Vec::new(),
            linenos: false,
            lineno_start: None,
            emphasize_lines: Vec::new(),
            force: false,
            span: Some(at(7, 4)),
        };
        let nodes = [Node::Directive {
            directive: Directive::CodeBlock(code),
            block: Some(marker),
        }];

        // When
        let targets = explicit_targets(&nodes);

        // Then — the directive's line, as every other named directive's
        assert_eq!(targets[0].site, TargetSite::Block(Some(marker)));
        assert_eq!(
            targets[0].definition_span(Some(&source_map)),
            Some(at(3, 1))
        );
    }

    #[test]
    fn test_definition_span_falls_back_to_the_name_without_a_construct_position() {
        // Given
        let mut source_map = SourceMap::default();
        let span = at(3, 4);
        let id = source_map.record_name(span);
        let target = ExplicitTarget {
            name: TargetName::new("toc"),
            kind: ExplicitTargetKind::Internal,
            written: Some(id),
            site: TargetSite::Span(None),
        };

        // When / Then
        assert_eq!(target.definition_span(Some(&source_map)), Some(span));
        assert_eq!(target.name_span(Some(&source_map)), Some(span));
        assert_eq!(target.definition_span(None), None);
    }

    #[test]
    fn test_definition_span_prefers_the_construct() {
        // Given
        let mut source_map = SourceMap::default();
        let name = source_map.record_name(at(3, 4));
        let block = source_map.record_block_lines(at(3, 1));
        let target = ExplicitTarget {
            name: TargetName::new("a"),
            kind: ExplicitTargetKind::Internal,
            written: Some(name),
            site: TargetSite::Block(Some(block)),
        };

        // When / Then
        assert_eq!(target.definition_span(Some(&source_map)), Some(at(3, 1)));
    }

    #[test]
    fn test_explicit_targets_places_an_inline_target_at_its_name() {
        // Given
        let mut source_map = SourceMap::default();
        let written = at(3, 6);
        let id = source_map.record_name(written);
        let nodes = vec![Node::paragraph(vec![InlineNode::InternalTarget {
            text: "Spot".to_string(),
            name: Named::new(TargetName::new("spot"), Some(id)),
        }])];

        // When
        let targets = explicit_targets(&nodes);

        // Then
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name.as_str(), "spot");
        assert_eq!(targets[0].kind, ExplicitTargetKind::Inline);
        assert_eq!(targets[0].destination(), None);
        assert_eq!(targets[0].definition_span(Some(&source_map)), Some(written));
    }

    #[test]
    fn test_duplicate_explicit_targets_finds_a_label_and_an_inline_target() {
        // Given
        let inline = Node::paragraph(vec![InlineNode::InternalTarget {
            text: "Intro".to_string(),
            name: TargetName::new("intro").into(),
        }]);

        // When / Then
        assert_eq!(duplicated(&[label("intro"), inline]), ["intro"]);
    }

    #[test]
    fn test_explicit_targets_finds_those_inside_nested_markup() {
        // Given — a link whose text is partly bold, and a target inside it
        let nodes = vec![Node::paragraph(vec![InlineNode::Emphasis(vec![
            InlineNode::Hyperlink {
                text: vec![
                    InlineNode::Text("the ".to_string()),
                    InlineNode::Strong(vec![InlineNode::InternalTarget {
                        name: TargetName::new("spot").into(),
                        text: "spot".to_string(),
                    }]),
                ],
                target: HyperlinkTarget::embedded(LinkDestination::Uri("u".to_string())),
                span: None,
            },
        ])])];

        // When
        let targets = explicit_targets(&nodes);

        // Then
        let names: Vec<&str> = targets.iter().map(|target| target.name.as_str()).collect();
        assert_eq!(names, ["the spot", "spot"]);
    }
}
