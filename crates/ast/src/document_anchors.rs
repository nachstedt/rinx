//! The anchor `id`s of one document, no two alike.
//!
//! docutils keeps one id registry per document (`document.set_id`): whatever
//! asks for an id first gets the one its name makes, and whatever asks for a
//! taken one gets that id with a number after it. [`DocumentAnchors`] is that
//! registry's result. The analyzer records its answers in the index — the
//! outline, `:ref:` targets, `objects.inv` — and the renderer writes them on
//! the page, so a link and the element it lands on cannot disagree.
//!
//! Sections, labels and `:name:`s are handed ids in document order, as in
//! docutils. The ids of definitions that a reader predicts from what they
//! define — `term-…`, `equation-…`, `entity-…` — and of index entries
//! (`index-0`) come first: a section or label whose own id would be one of
//! them gives way, wherever it is written. docutils would let a section
//! written first keep it, moving the term or leaving the page with the
//! equation's id twice; this way a link to an entity needs nothing but its
//! name, and a term's or an equation's id depends on the page's other terms or
//! equations alone. Two of those can ask for one id (`C` and `C++`, `a_b` and
//! `a b`), so they are numbered among themselves, as Sphinx numbers terms, and
//! the index records the outcome.
//!
//! A domain object's id (`py:function:run`) is left out: its colons keep it
//! apart from every section's.

use std::collections::{BTreeMap, BTreeSet};

use crate::anchor_naming::entity_anchor;
use crate::chained_targets::ChainedTargets;
use crate::directive::Directive;
use crate::explicit_target::{ExplicitTarget, ExplicitTargetKind, targets_of_node};
use crate::inline_children::inline_nodes;
use crate::inline_lists::for_each_inline_list;
use crate::inline_node::{InlineNode, written_name};
use crate::node::Node;
use crate::rubric::Rubric;
use crate::section_id::{AnchorIdAllocator, SectionId, section_slug};
use crate::target_name::TargetName;
use crate::term_name::TermName;
use crate::visit::walk_nodes;

/// Which `id` each section, label, `:name:` and inline target of a document
/// carries.
#[derive(Debug, Clone, Default)]
pub struct DocumentAnchors {
    /// The id of every top-level heading, keyed by its index in the
    /// document's node list.
    sections: BTreeMap<usize, SectionId>,
    /// The id of every label, `:name:` and inline target.
    targets: BTreeMap<TargetName, String>,
    /// The id of every rubric that is a heading of Markdown, keyed by its
    /// address: it may stand anywhere.
    rubrics: BTreeMap<usize, SectionId>,
    /// The id of every glossary term.
    terms: BTreeMap<TermName, String>,
    /// The id of every labelled equation but a `:nowrap:` one, which is
    /// written without.
    equations: BTreeMap<TargetName, String>,
    /// The labels whose id the section below them carries.
    on_section: BTreeSet<TargetName>,
    /// The labels chained to a target with a destination, which no place in
    /// the document stands for.
    chained: BTreeSet<TargetName>,
    /// Holds every id above, so what is still to be named avoids them.
    allocator: AnchorIdAllocator,
}

impl DocumentAnchors {
    /// Hands out the ids of the document whose top-level nodes are `nodes`.
    ///
    /// A section directly below a label spelled as the same id shares it:
    /// docutils moves the ids of a target onto the element after it. A
    /// name defined twice keeps the id of its first definition; the later
    /// ones get none (`docs/decisions/039-duplicate-definitions.md`).
    ///
    /// Only *top-level* headings are sections. A heading nested inside a
    /// directive body is not one — reStructuredText has no such construct —
    /// so it receives no id and never appears in a document outline.
    #[must_use]
    pub fn of(nodes: &[Node]) -> Self {
        let mut anchors = Self::default();
        anchors.take_definition_ids(nodes);
        let chained = ChainedTargets::of(nodes);
        // The labels standing directly above the node at hand.
        let mut labels_above: Vec<TargetName> = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            // Before the section itself: docutils names the inline targets
            // of a title while it reads it.
            let named = anchors.name_targets(node, &chained);
            if let Node::Heading { name, text, .. } = node {
                let title = written_name(name.as_deref(), text);
                let id = anchors.name_section(&title, &labels_above);
                anchors.sections.insert(index, id);
            }
            if node.hands_targets_on() {
                labels_above.extend(named);
            } else {
                labels_above.clear();
            }
        }
        anchors
    }

    /// The id of every top-level heading, keyed by that heading's index in
    /// the document's node list — not by title, since two headings can share
    /// one, and that is exactly the case where a mismatch would be silent.
    #[must_use]
    pub fn sections(&self) -> &BTreeMap<usize, SectionId> {
        &self.sections
    }

    /// The ids of the sections of each title among `nodes`, the document's —
    /// every title being an implicit target, which stands for nothing when
    /// two sections have it.
    #[must_use]
    pub fn sections_by_title(&self, nodes: &[Node]) -> BTreeMap<TargetName, Vec<SectionId>> {
        let mut by_title: BTreeMap<TargetName, Vec<SectionId>> = BTreeMap::new();
        for (index, id) in &self.sections {
            if let Some(Node::Heading { name, text, .. }) = nodes.get(*index) {
                by_title
                    .entry(TargetName::new(&written_name(name.as_deref(), text)))
                    .or_default()
                    .push(id.clone());
            }
        }
        by_title
    }

    /// The id the label, `:name:` or inline target `name` carries — for a name
    /// this document does not define, the name itself. An entity's id is
    /// [`entity_anchor`]'s.
    #[must_use]
    pub fn target<'a>(&'a self, name: &'a TargetName) -> &'a str {
        self.targets.get(name).map_or(name.as_str(), String::as_str)
    }

    /// The id `rubric`, one of the document's own and no copy, carries as a
    /// heading of Markdown that starts no section. `None` for a directive.
    #[must_use]
    pub fn rubric(&self, rubric: &Rubric) -> Option<&SectionId> {
        self.rubrics.get(&address(rubric))
    }

    /// The id the glossary term `name` carries, or `None` for a term this
    /// document does not define. A term defined twice has one, its first
    /// definition's.
    #[must_use]
    pub fn term(&self, name: &TermName) -> Option<&str> {
        self.terms.get(name).map(String::as_str)
    }

    /// The id the equation labelled `label` carries, or `None` for a label no
    /// numbered equation of this document has. A label given to two has one,
    /// the first equation's.
    #[must_use]
    pub fn equation(&self, label: &TargetName) -> Option<&str> {
        self.equations.get(label).map(String::as_str)
    }

    /// Whether the label `name` needs an anchor of its own: not when the
    /// section below it carries its id, nor when it leads where the target
    /// below it does.
    #[must_use]
    pub fn needs_anchor(&self, name: &TargetName) -> bool {
        !self.on_section.contains(name) && !self.chained.contains(name)
    }

    /// An allocator every id of the document is already taken in, for what
    /// only the renderer names: a `.. contents::` and its entries, and a
    /// templated entity declared under an id a second time.
    #[must_use]
    pub fn allocator(&self) -> AnchorIdAllocator {
        self.allocator.clone()
    }

    /// Takes the ids that follow from what a definition anywhere in `nodes` is
    /// called, a glossary term's and an equation's among them, and those the
    /// parser numbered its index entries with.
    fn take_definition_ids(&mut self, nodes: &[Node]) {
        let Self {
            allocator,
            terms,
            equations,
            ..
        } = self;
        walk_nodes(nodes, &mut |node| {
            let Node::Directive { directive, .. } = node else {
                return;
            };
            match directive {
                Directive::Glossary { entries, .. } => {
                    for term in entries.iter().flat_map(|entry| &entry.terms) {
                        if !terms.contains_key(&term.name) {
                            terms.insert(term.name.clone(), allocator.allocate_term(&term.name));
                        }
                    }
                }
                Directive::Math {
                    label: Some(label),
                    nowrap: false,
                    ..
                } => {
                    let label = label.value();
                    if !equations.contains_key(label) {
                        equations.insert(label.clone(), allocator.allocate_equation(label));
                    }
                }
                Directive::Entity(entity) => {
                    allocator.reserve(entity_anchor(entity.id.value().as_str()));
                }
                Directive::Index { id, .. } => allocator.reserve(id),
                _ => {}
            }
        });
        for_each_inline_list(nodes, &mut |inlines| {
            for inline in inline_nodes(inlines) {
                if let InlineNode::RegistryReference { index_id, .. }
                | InlineNode::IndexReference { index_id, .. } = inline
                {
                    allocator.reserve(index_id);
                }
            }
        });
    }

    /// The id for the next section, titled `title` and standing directly
    /// below `labels`.
    fn name_section(&mut self, title: &str, labels: &[TargetName]) -> SectionId {
        let slug = section_slug(title);
        let shared = labels
            .iter()
            .find(|label| !slug.is_empty() && section_slug(label.as_str()) == slug)
            .and_then(|label| {
                let id = SectionId::from_normalized(self.targets.get(label)?)?;
                Some((label.clone(), id))
            });
        match shared {
            Some((label, id)) => {
                self.on_section.insert(label);
                id
            }
            None => self.allocator.allocate_section(title),
        }
    }

    /// Hands out the ids of the labels, `:name:`s, inline targets and rubrics
    /// `node` and everything nested in it define, returning the names given one
    /// now.
    fn name_targets(&mut self, node: &Node, chained: &ChainedTargets<'_>) -> Vec<TargetName> {
        let mut named = Vec::new();
        walk_nodes(std::slice::from_ref(node), &mut |node| {
            let mut targets = Vec::new();
            targets_of_node(node, chained, &mut targets);
            named.extend(self.name_explicit_targets(targets));
            if let Node::Directive {
                directive: Directive::Rubric(rubric),
                ..
            } = node
                && let Some(name) = &rubric.implicit_name
            {
                let id = self.allocator.allocate_rubric(name);
                self.rubrics.insert(address(rubric), id);
            }
        });
        named
    }

    /// Hands out the ids of `targets`, returning the names given one now.
    fn name_explicit_targets(&mut self, targets: Vec<ExplicitTarget<'_>>) -> Vec<TargetName> {
        let mut named = Vec::new();
        for target in targets {
            let id = match target.kind {
                ExplicitTargetKind::Chained(_) => {
                    self.chained.insert(target.name);
                    continue;
                }
                ExplicitTargetKind::Entity | ExplicitTargetKind::Destination(_) => continue,
                ExplicitTargetKind::Internal | ExplicitTargetKind::Inline
                    if self.targets.contains_key(&target.name) =>
                {
                    continue;
                }
                ExplicitTargetKind::Internal | ExplicitTargetKind::Inline => {
                    self.allocator.allocate_target(target.name.as_str())
                }
            };
            self.targets.insert(target.name.clone(), id);
            named.push(target.name);
        }
        named
    }
}

/// The key a rubric is looked up by.
fn address(rubric: &Rubric) -> usize {
    std::ptr::from_ref(rubric) as usize
}

/// The id of every top-level heading in `nodes`, a document's node list,
/// keyed by that heading's index — [`DocumentAnchors::sections`], for a
/// caller that needs nothing else.
#[must_use]
pub fn allocate_section_ids(nodes: &[Node]) -> BTreeMap<usize, SectionId> {
    DocumentAnchors::of(nodes).sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admonition_kind::AdmonitionKind;
    use crate::entity::{EntityBody, EntityId};
    use crate::glossary_entry::{GlossaryEntry, GlossaryTerm};

    fn heading(title: &str) -> Node {
        Node::Heading {
            name: None,
            level: 2,
            text: vec![InlineNode::Text(title.to_string())],
            block: None,
        }
    }

    fn label(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    fn paragraph() -> Node {
        Node::paragraph(vec![InlineNode::Text("Text.".to_string())])
    }

    fn equation(name: &str, nowrap: bool) -> Node {
        Node::directive(Directive::Math {
            parts: Vec::new(),
            label: Some(TargetName::new(name).into()),
            nowrap,
            classes: Vec::new(),
            span: None,
        })
    }

    fn section_ids(nodes: &[Node]) -> Vec<String> {
        allocate_section_ids(nodes)
            .values()
            .map(|id| id.as_str().to_string())
            .collect()
    }

    fn target_id(nodes: &[Node], name: &str) -> String {
        DocumentAnchors::of(nodes)
            .target(&TargetName::new(name))
            .to_string()
    }

    #[test]
    fn test_allocate_section_ids_keys_by_node_index() {
        // Given — a paragraph between the headings, so the indices are not
        // simply 0 and 1.
        let nodes = vec![heading("Guide"), paragraph(), heading("Getting Started")];

        // When
        let ids = allocate_section_ids(&nodes);

        // Then
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[&0].as_str(), "guide");
        assert_eq!(ids[&2].as_str(), "getting-started");
    }

    #[test]
    fn test_allocate_section_ids_disambiguates_repeated_titles() {
        // Given — the case where a title-keyed map would silently collide.
        let nodes = vec![heading("Overview"), heading("Overview")];

        // When / Then
        assert_eq!(section_ids(&nodes), ["overview", "overview-1"]);
    }

    #[test]
    fn test_a_section_is_identified_by_its_written_name() {
        // Given
        let nodes = vec![Node::Heading {
            level: 2,
            name: Some("What's new".to_string()),
            text: vec![InlineNode::Text("What\u{2019}s new".to_string())],
            block: None,
        }];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.sections()[&0].as_str(), "what-s-new");
        assert!(
            anchors
                .sections_by_title(&nodes)
                .contains_key(&TargetName::new("what's new"))
        );
    }

    #[test]
    fn test_sections_by_title_lists_every_section_of_a_title() {
        // Given
        let nodes = vec![
            heading("Usage"),
            heading("Getting Started"),
            heading("Usage"),
        ];

        // When
        let by_title = DocumentAnchors::of(&nodes).sections_by_title(&nodes);

        // Then
        let ids = |title: &str| -> Vec<&str> {
            by_title[&TargetName::new(title)]
                .iter()
                .map(SectionId::as_str)
                .collect()
        };
        assert_eq!(ids("usage"), ["usage", "usage-1"]);
        assert_eq!(ids("getting started"), ["getting-started"]);
    }

    /// A rubric called `title`, as a heading of Markdown in a quote is one.
    fn quoted_rubric(title: &str, is_heading: bool) -> Node {
        Node::BlockQuote {
            content: vec![Node::directive(Directive::Rubric(Box::new(Rubric {
                title: vec![InlineNode::Text(title.to_string())],
                heading_level: None,
                classes: Vec::new(),
                name: None,
                implicit_name: is_heading.then(|| title.to_string()),
                span: None,
            })))],
            attribution: None,
            block: None,
        }
    }

    /// The id of the rubric in `quote`, one of the nodes of `anchors`.
    fn rubric_id<'a>(anchors: &'a DocumentAnchors, quote: &Node) -> Option<&'a str> {
        let Node::BlockQuote { content, .. } = quote else {
            panic!("a quote: {quote:?}");
        };
        let Node::Directive {
            directive: Directive::Rubric(rubric),
            ..
        } = &content[0]
        else {
            panic!("a rubric: {content:?}");
        };
        anchors.rubric(rubric).map(SectionId::as_str)
    }

    #[test]
    fn test_a_rubric_made_of_a_heading_takes_its_id_in_document_order() {
        // Given
        let nodes = vec![
            quoted_rubric("Usage", true),
            heading("Usage"),
            quoted_rubric("Usage", true),
            quoted_rubric("Usage", false),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(rubric_id(&anchors, &nodes[0]), Some("usage"));
        assert_eq!(anchors.sections()[&1].as_str(), "usage-1");
        assert_eq!(rubric_id(&anchors, &nodes[2]), Some("usage-2"));
        assert_eq!(rubric_id(&anchors, &nodes[3]), None);
        assert_eq!(rubric_id(&anchors, &nodes[2].clone()), None, "a copy");
    }

    #[test]
    fn test_a_label_written_before_a_section_of_its_name_keeps_the_id() {
        // Given
        let nodes = vec![label("setup"), paragraph(), heading("Setup")];

        // When / Then
        assert_eq!(target_id(&nodes, "setup"), "setup");
        assert_eq!(section_ids(&nodes), ["setup-1"]);
    }

    #[test]
    fn test_a_section_written_before_a_label_of_its_title_keeps_the_id() {
        // Given
        let nodes = vec![heading("Setup"), label("setup"), paragraph()];

        // When / Then
        assert_eq!(section_ids(&nodes), ["setup"]);
        assert_eq!(target_id(&nodes, "setup"), "setup-1");
    }

    #[test]
    fn test_a_label_nested_in_a_directive_takes_its_id_in_document_order() {
        // Given
        let nodes = vec![
            Node::directive(Directive::Admonition {
                kind: AdmonitionKind::Note,
                title: None,
                collapsible: None,
                body: vec![label("setup")],
            }),
            heading("Setup"),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.target(&TargetName::new("setup")), "setup");
        assert_eq!(anchors.sections()[&1].as_str(), "setup-1");
        assert!(anchors.needs_anchor(&TargetName::new("setup")));
    }

    #[test]
    fn test_a_label_chained_to_a_destination_takes_no_id() {
        // Given — the section below would otherwise give way to it
        let nodes = vec![
            label("setup"),
            Node::Target {
                name: TargetName::new("site").into(),
                destination: Some(crate::LinkDestination::Uri("https://a.example".to_string())),
                block: None,
            },
            heading("Setup"),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.sections()[&2].as_str(), "setup");
        assert!(!anchors.needs_anchor(&TargetName::new("setup")));
    }

    #[test]
    fn test_an_anonymous_target_between_a_label_and_its_section_keeps_them_together() {
        // Given
        let nodes = vec![
            label("sec"),
            Node::AnonymousTarget {
                destination: None,
                block: None,
            },
            heading("Sec"),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.sections()[&2].as_str(), "sec");
        assert!(!anchors.needs_anchor(&TargetName::new("sec")));
    }

    #[test]
    fn test_a_section_shares_the_id_of_a_label_directly_above_it() {
        // Given — a chain of labels, one spelling the title.
        let nodes = vec![label("sec"), label("intro"), heading("Sec")];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.sections()[&2].as_str(), "sec");
        assert!(!anchors.needs_anchor(&TargetName::new("sec")));
        assert!(anchors.needs_anchor(&TargetName::new("intro")));
        assert_eq!(anchors.target(&TargetName::new("intro")), "intro");
    }

    #[test]
    fn test_a_section_shares_the_suffixed_id_of_a_label_directly_above_it() {
        // Given — an earlier section of the same title took the plain id.
        let nodes = vec![heading("Setup"), label("setup"), heading("Setup")];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(section_ids(&nodes), ["setup", "setup-1"]);
        assert_eq!(anchors.target(&TargetName::new("setup")), "setup-1");
        assert!(!anchors.needs_anchor(&TargetName::new("setup")));
    }

    #[test]
    fn test_a_comment_ends_a_label_chain() {
        // Given
        let nodes = vec![label("sec"), Node::Comment, heading("Sec")];

        // When / Then
        assert_eq!(section_ids(&nodes), ["sec-1"]);
    }

    #[test]
    fn test_a_label_defined_twice_keeps_the_id_of_its_first_definition() {
        // Given — the second stands above a section of its name.
        let nodes = vec![label("sec"), paragraph(), label("sec"), heading("Sec")];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.target(&TargetName::new("sec")), "sec");
        assert_eq!(anchors.sections()[&3].as_str(), "sec-1");
        assert!(anchors.needs_anchor(&TargetName::new("sec")));
    }

    #[test]
    fn test_an_external_target_takes_no_id() {
        // Given
        let nodes = vec![
            Node::Target {
                name: TargetName::new("setup").into(),
                destination: Some(crate::LinkDestination::Uri("https://a.example".into())),
                block: None,
            },
            heading("Setup"),
        ];

        // When / Then
        assert_eq!(section_ids(&nodes), ["setup"]);
    }

    #[test]
    fn test_a_section_gives_way_to_a_definition_of_a_predictable_id() {
        // Given — a term, an equation, an entity, an index entry and an index
        // role, each written below the section whose slug is its id.
        let nodes = vec![
            heading("Term widget"),
            heading("Equation euler"),
            heading("Entity foo"),
            heading("Index 0"),
            heading("Index 1"),
            Node::directive(Directive::Glossary {
                entries: vec![GlossaryEntry {
                    terms: vec![GlossaryTerm::unplaced("widget")],
                    definition: Vec::new(),
                }],
                sorted: false,
            }),
            equation("euler", false),
            Node::directive(Directive::Entity(Box::new(EntityBody {
                type_name: "req".to_string(),
                id: EntityId::new("foo").unwrap().into(),
                attributes: BTreeMap::new(),
                relations: BTreeMap::new(),
                sections: Vec::new(),
                span: None,
                relation_spans: BTreeMap::new(),
            }))),
            Node::directive(Directive::Index {
                entries: Vec::new(),
                id: "index-0".to_string(),
            }),
            Node::paragraph(vec![InlineNode::IndexReference {
                title: "loop".to_string(),
                entries: Vec::new(),
                index_id: "index-1".to_string(),
                span: None,
            }]),
        ];

        // When / Then
        assert_eq!(
            section_ids(&nodes),
            [
                "term-widget-1",
                "equation-euler-1",
                "entity-foo-1",
                "index-0-1",
                "index-1-1"
            ]
        );
    }

    #[test]
    fn test_term_ids_depend_on_the_terms_of_the_page_alone() {
        // Given — a section and a label written first, two terms asking for
        // one id, and one of them defined again
        let nodes = vec![
            heading("Term 0"),
            label("term-0"),
            Node::directive(Directive::Glossary {
                entries: ["C", "C++", "GIL", "C++"]
                    .map(|name| GlossaryEntry {
                        terms: vec![GlossaryTerm::unplaced(name)],
                        definition: Vec::new(),
                    })
                    .into(),
                sorted: false,
            }),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        let id = |name: &str| anchors.term(&TermName::new(name)).map(str::to_string);
        assert_eq!(id("C").as_deref(), Some("term-C"));
        assert_eq!(id("C++").as_deref(), Some("term-0"));
        assert_eq!(id("GIL").as_deref(), Some("term-GIL"));
        assert_eq!(id("gil"), None);
        assert_eq!(section_ids(&nodes), ["term-0-1"]);
    }

    #[test]
    fn test_equation_ids_depend_on_the_equations_of_the_page_alone() {
        // Given — a section and a label written first, two equations asking
        // for one id, one of them defined again, and one written without id
        let nodes = vec![
            heading("Equation 0"),
            label("equation a b"),
            equation("a_b", false),
            equation("a b", false),
            equation("a_b", false),
            equation("raw", true),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        let id = |label: &str| anchors.equation(&TargetName::new(label));
        assert_eq!(id("a_b"), Some("equation-a-b"));
        assert_eq!(id("a b"), Some("equation-0"));
        assert_eq!(id("raw"), None);
        assert_eq!(section_ids(&nodes), ["equation-0-1"]);
        assert_eq!(target_id(&nodes, "equation a b"), "equation-a-b-1");
    }

    #[test]
    fn test_a_label_gives_way_to_a_definition_of_a_predictable_id() {
        // Given
        let nodes = vec![label("equation-euler"), equation("euler", false)];

        // When / Then
        assert_eq!(target_id(&nodes, "equation-euler"), "equation-euler-1");
    }

    #[test]
    fn test_a_nowrap_equation_takes_no_id() {
        // Given — it is written without one.
        let nodes = vec![heading("Equation euler"), equation("euler", true)];

        // When / Then
        assert_eq!(section_ids(&nodes), ["equation-euler"]);
    }

    #[test]
    fn test_a_label_is_spelled_as_docutils_spells_an_id() {
        // Given — the last leaves nothing of its name
        let nodes = vec![
            label("My label"),
            paragraph(),
            label("foo_bar"),
            paragraph(),
            label("3.4-changes"),
            paragraph(),
            label("\u{6587}"),
        ];

        // When / Then
        assert_eq!(target_id(&nodes, "my label"), "my-label");
        assert_eq!(target_id(&nodes, "foo_bar"), "foo-bar");
        assert_eq!(target_id(&nodes, "3.4-changes"), "changes");
        assert_eq!(target_id(&nodes, "\u{6587}"), "target-1");
    }

    #[test]
    fn test_labels_spelled_as_one_id_are_numbered() {
        // Given
        let nodes = vec![label("foo_bar"), label("foo-bar"), label("foo bar")];

        // When / Then
        assert_eq!(target_id(&nodes, "foo_bar"), "foo-bar");
        assert_eq!(target_id(&nodes, "foo-bar"), "foo-bar-1");
        assert_eq!(target_id(&nodes, "foo bar"), "foo-bar-2");
    }

    #[test]
    fn test_a_section_shares_the_id_of_a_label_spelled_like_its_title() {
        // Given — two names, one id
        let nodes = vec![label("getting_started"), heading("Getting Started")];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.sections()[&1].as_str(), "getting-started");
        assert!(!anchors.needs_anchor(&TargetName::new("getting_started")));
    }

    #[test]
    fn test_a_label_and_a_section_leaving_no_id_stay_apart() {
        // Given — neither name holds a character an id may hold
        let nodes = vec![label("\u{6587}"), heading("\u{6587}")];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then
        assert_eq!(anchors.target(&TargetName::new("\u{6587}")), "target-1");
        assert_eq!(anchors.sections()[&1].as_str(), "section-1");
        assert!(anchors.needs_anchor(&TargetName::new("\u{6587}")));
    }

    #[test]
    fn test_target_is_the_name_for_one_the_document_does_not_define() {
        // Given / When / Then
        assert_eq!(target_id(&[], "my label"), "my label");
    }

    #[test]
    fn test_allocator_avoids_every_id_of_the_document() {
        // Given
        let nodes = vec![label("contents"), heading("Guide"), equation("e", false)];

        // When
        let mut allocator = DocumentAnchors::of(&nodes).allocator();

        // Then
        assert_eq!(allocator.allocate("contents"), "contents-1");
        assert_eq!(allocator.allocate("guide"), "guide-1");
        assert_eq!(allocator.allocate("equation-e"), "equation-e-1");
    }

    #[test]
    fn test_an_inline_target_takes_its_id_before_the_section_it_titles() {
        // Given
        let inline = |text: &str| InlineNode::InternalTarget {
            text: text.to_string(),
            name: TargetName::new(text).into(),
        };
        let nodes = vec![
            Node::Heading {
                name: None,
                level: 2,
                text: vec![inline("The Setup")],
                block: None,
            },
            Node::paragraph(vec![inline("the setup"), inline("the  set-up!")]),
        ];

        // When
        let anchors = DocumentAnchors::of(&nodes);

        // Then — spelled as docutils spells an id; the name written again
        // keeps its first
        assert_eq!(anchors.target(&TargetName::new("the setup")), "the-setup");
        assert_eq!(
            anchors.target(&TargetName::new("the set-up!")),
            "the-set-up"
        );
        assert_eq!(anchors.sections()[&0].as_str(), "the-setup-1");
    }
}
