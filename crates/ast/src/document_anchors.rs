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

#[cfg(test)]
mod definition_tests;
#[cfg(test)]
mod label_tests;
#[cfg(test)]
mod section_tests;
#[cfg(test)]
mod test_support;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::anchor_naming::entity_anchor;
use crate::chained_targets::ChainedTargets;
use crate::children::{Child, for_each_child};
use crate::directive::Directive;
use crate::explicit_target::{ExplicitTarget, ExplicitTargetKind, targets_of_node};
use crate::heading_slug::HeadingSlug;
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
    /// The id of every heading that starts a section, those in the content of
    /// domain objects included, keyed by the address of its node.
    section_ids: BTreeMap<usize, SectionId>,
    /// The id of every label, `:name:` and inline target.
    targets: BTreeMap<TargetName, String>,
    /// The id of every rubric that is a heading of Markdown, keyed by its
    /// address: it may stand anywhere.
    rubrics: BTreeMap<usize, SectionId>,
    /// The slugs an element of its own carries as its id.
    slugs: BTreeSet<String>,
    /// The id of every glossary term.
    terms: BTreeMap<TermName, String>,
    /// Every labelled equation.
    equations: BTreeMap<TargetName, LabelledEquation>,
    /// Every equation with a number and no label, keyed by the address of its
    /// directive.
    unlabelled_equations: BTreeMap<usize, NumberedEquation>,
    /// The labels whose id the section below them carries.
    on_section: BTreeSet<TargetName>,
    /// The labels chained to a target with a destination, which no place in
    /// the document stands for.
    chained: BTreeSet<TargetName>,
    /// Holds every id above, so what is still to be named avoids them.
    allocator: AnchorIdAllocator,
}

/// An equation with a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumberedEquation {
    /// Counted from 1 in each document, over all that have one — Sphinx's
    /// behaviour with `math_number_all` and `math_numfig` both off, which are
    /// the only settings rinx supports.
    pub number: usize,
    /// The id it carries.
    pub id: String,
}

/// An equation with a number and a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelledEquation {
    /// Its number and id.
    pub numbered: NumberedEquation,
    /// Whether its label is its `:name:` too, a target of `:ref:`: for want of a
    /// `:label:`, or because both are written alike.
    pub is_labelled_by_name: bool,
}

impl DocumentAnchors {
    /// Hands out the ids of the document whose top-level nodes are `nodes`.
    ///
    /// A section directly below a label spelled as the same id shares it:
    /// docutils moves the ids of a target onto the element after it. A
    /// name defined twice keeps the id of its first definition; the later
    /// ones get none (`docs/decisions/039-duplicate-definitions.md`).
    ///
    /// A heading starts a section at the top level and in the content of a
    /// domain object there. One anywhere else, such as in a note, is misplaced:
    /// it gets no id. So does one in a domain object in a note, which the parser
    /// reports as well, while Sphinx makes it a section.
    #[must_use]
    pub fn of(nodes: &[Node]) -> Self {
        let mut anchors = Self::default();
        anchors.take_definition_ids(nodes);
        anchors.name_blocks(nodes, &ChainedTargets::of(nodes));
        let top_level = nodes.iter().enumerate();
        anchors.sections = top_level
            .filter_map(|(index, node)| Some((index, anchors.section(node)?.clone())))
            .collect();
        anchors.take_slugs(nodes);
        anchors
    }

    /// The id of every top-level heading, keyed by that heading's index in
    /// the document's node list — not by title, since two headings can share
    /// one, and that is exactly the case where a mismatch would be silent.
    #[must_use]
    pub fn sections(&self) -> &BTreeMap<usize, SectionId> {
        &self.sections
    }

    /// The id of the section that `heading`, one of the document's own nodes and
    /// no copy, starts. `None` for a heading where none may stand, and for any
    /// other node.
    #[must_use]
    pub fn section(&self, heading: &Node) -> Option<&SectionId> {
        self.section_ids.get(&address::<Node>(heading))
    }

    /// Every heading among `nodes`, the document's, that starts a section, with
    /// its id, in document order: those in the content of domain objects too.
    #[must_use]
    pub fn section_headings<'a>(&'a self, nodes: &'a [Node]) -> Vec<(&'a Node, &'a SectionId)> {
        let mut headings = Vec::new();
        walk_nodes(nodes, &mut |node| {
            headings.extend(self.section(node).map(|id| (node, id)));
        });
        headings
    }

    /// The ids of the sections of each title among `nodes`, the document's —
    /// every title being an implicit target, which stands for nothing when
    /// two sections have it.
    #[must_use]
    pub fn sections_by_title(&self, nodes: &[Node]) -> BTreeMap<TargetName, Vec<SectionId>> {
        let mut by_title: BTreeMap<TargetName, Vec<SectionId>> = BTreeMap::new();
        for (heading, id) in self.section_headings(nodes) {
            if let Node::Heading { name, text, .. } = heading {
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
        self.rubrics.get(&address::<Rubric>(rubric))
    }

    /// Whether the slug of a heading needs an anchor of its own beside the
    /// heading's id.
    #[must_use]
    pub fn slug_needs_anchor(&self, slug: &HeadingSlug) -> bool {
        self.slugs.contains(slug.as_str())
    }

    /// The id the glossary term `name` carries, or `None` for a term this
    /// document does not define. A term defined twice has one, its first
    /// definition's.
    #[must_use]
    pub fn term(&self, name: &TermName) -> Option<&str> {
        self.terms.get(name).map(String::as_str)
    }

    /// The equation labelled `label`, or `None` for a label no equation of this document has. For a label given to two it is the
    /// first, and each of them counts.
    ///
    /// An unlabelled equation does not count, so that `(1)` and `(2)` stay
    /// adjacent to the reader, unless it has a number all the same.
    #[must_use]
    pub fn equation(&self, label: &TargetName) -> Option<&LabelledEquation> {
        self.equations.get(label)
    }

    /// Every equation with a label and a number.
    pub fn equations(&self) -> impl Iterator<Item = (&TargetName, &LabelledEquation)> {
        self.equations.iter()
    }

    /// The number and id of the equation `directive` is, one of the document's
    /// own and no copy, if it has these without a label.
    #[must_use]
    pub fn unlabelled_equation(&self, directive: &Directive) -> Option<&NumberedEquation> {
        self.unlabelled_equations
            .get(&address::<Directive>(directive))
    }

    /// The number and id of every equation in `nodes`, a part of the document
    /// and no copy, that has these without a label: one for each of
    /// [`equations_numbered_without_label`], in its order.
    #[must_use]
    pub fn unlabelled_equations_in(&self, nodes: &[Node]) -> Vec<NumberedEquation> {
        equations_numbered_without_label(nodes)
            .into_iter()
            .filter_map(|directive| self.unlabelled_equation(directive))
            .cloned()
            .collect()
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
            unlabelled_equations,
            ..
        } = self;
        let mut numbers = 1..;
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
                Directive::Math { .. } if directive.is_numbered_without_label() => {
                    let equation = NumberedEquation {
                        number: numbers.next().unwrap_or_default(),
                        id: allocator.allocate_equation(""),
                    };
                    unlabelled_equations.insert(address::<Directive>(directive), equation);
                }
                Directive::Math { name, .. } => {
                    let Some(written) = directive.equation_label() else {
                        return;
                    };
                    let written = written.value();
                    let number = numbers.next().unwrap_or_default();
                    equations
                        .entry(written.clone())
                        .or_insert_with(|| LabelledEquation {
                            numbered: NumberedEquation {
                                number,
                                id: allocator.allocate_equation(written.as_str()),
                            },
                            is_labelled_by_name: name
                                .as_ref()
                                .is_some_and(|it| it.value() == written),
                        });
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

    /// Takes the slugs of the headings in `nodes` that are no id yet: last, as
    /// MyST-Parser's `AddSlugIds`, so that every other id is what it is without
    /// them.
    fn take_slugs(&mut self, nodes: &[Node]) {
        let mut wanted = Vec::new();
        walk_nodes(nodes, &mut |node| match node {
            Node::Heading { slug, .. } => wanted.extend(slug),
            Node::Directive {
                directive: Directive::Rubric(rubric),
                ..
            } => wanted.extend(&rubric.slug),
            _ => {}
        });
        for slug in wanted.into_iter().filter(|slug| slug.is_in_page()) {
            if self.allocator.take(slug.as_str()) {
                self.slugs.insert(slug.as_str().to_string());
            }
        }
    }

    /// Hands out the ids of `nodes`, a list whose headings start sections, and
    /// of everything nested in it.
    fn name_blocks(&mut self, nodes: &[Node], chained: &ChainedTargets<'_>) {
        // The labels standing directly above the node at hand.
        let mut labels_above: Vec<TargetName> = Vec::new();
        for node in nodes {
            // Before the section itself: docutils names the inline targets
            // of a title while it reads it.
            let named = self.name_targets(node, chained);
            if let Node::Heading { name, text, .. } = node {
                let title = written_name(name.as_deref(), text);
                let id = self.name_section(&title, &labels_above);
                self.section_ids.insert(address::<Node>(node), id);
            }
            if node.hands_targets_on() {
                labels_above.extend(named);
            } else {
                labels_above.clear();
            }
        }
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

    /// Hands out the ids of what `node`, of a list whose headings start
    /// sections, and everything nested in it define, but for the section `node`
    /// may start itself. Returns the names that `node` was given one for now.
    fn name_targets(&mut self, node: &Node, chained: &ChainedTargets<'_>) -> Vec<TargetName> {
        let named = self.name_own_targets(node, chained);
        if let Node::Directive {
            directive: Directive::DomainObject { object },
            ..
        } = node
        {
            self.name_blocks(object.body(), chained);
            return named;
        }
        for_each_child(node, &mut |child| {
            if let Child::Nodes(nodes) = child {
                walk_nodes(nodes, &mut |node| {
                    self.name_own_targets(node, chained);
                });
            }
        });
        named
    }

    /// Hands out the ids of the labels, `:name:`s, inline targets and the rubric
    /// that `node` itself defines, returning the names given one now.
    fn name_own_targets(&mut self, node: &Node, chained: &ChainedTargets<'_>) -> Vec<TargetName> {
        let mut targets = Vec::new();
        targets_of_node(node, chained, &mut targets);
        let named = self.name_explicit_targets(targets);
        if let Node::Directive {
            directive: Directive::Rubric(rubric),
            ..
        } = node
            && let Some(name) = &rubric.implicit_name
        {
            let id = self.allocator.allocate_rubric(name);
            self.rubrics.insert(address::<Rubric>(rubric), id);
        }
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

/// Every equation in `nodes` that has a number without a label, in document
/// order.
#[must_use]
pub fn equations_numbered_without_label(nodes: &[Node]) -> Vec<&Directive> {
    let mut equations = Vec::new();
    walk_nodes(nodes, &mut |node| {
        if let Node::Directive { directive, .. } = node
            && directive.is_numbered_without_label()
        {
            equations.push(directive);
        }
    });
    equations
}

/// The key that a part of the document without a name is looked up by.
/// `T` is to be written out: a reference to the `Box` around one has another.
fn address<T>(part: &T) -> usize {
    std::ptr::from_ref(part) as usize
}

/// The id of every top-level heading in `nodes`, a document's node list,
/// keyed by that heading's index — [`DocumentAnchors::sections`], for a
/// caller that needs nothing else.
#[must_use]
pub fn allocate_section_ids(nodes: &[Node]) -> BTreeMap<usize, SectionId> {
    DocumentAnchors::of(nodes).sections
}
