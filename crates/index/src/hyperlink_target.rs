//! Resolving a named hyperlink reference (`` `name`_ ``, and an image's
//! `:target: name_`) to the href it links.
//!
//! In docutils a named reference resolves within its own document only — a
//! label in another document is reached with `:ref:`, never with `name_` —
//! so a document is asked for its own targets and nothing else:
//!
//! - its **external** targets (`.. _name: https://…`), read from the
//!   document itself. They are never put in the shared [`ProjectIndex`]: two
//!   documents may each give a name a different URL. That is also why a
//!   document rendered on its own finds them without any index at all.
//! - its **internal** targets — a `.. _label:`, a `:name:`, an entity —
//!   read from the index entries recorded for this document, so the analyzer
//!   stays the one place that decides what a target is and where it anchors.
//! - its **section titles**, each an implicit target of its own section, as
//!   docutils makes them. An explicit target of the same name wins.
//!
//! A name standing for two different things within one of these kinds stands
//! for neither: picking one would depend on which was written first, and
//! docutils refuses such a reference too. So does an explicit target name the
//! document defines twice — even two labels, which anchor alike — as
//! `rinx_ast::duplicate_explicit_targets` decides for every phase.
//!
//! An explicit target may also be an *alias* of another: `.. _a: b_`, or the
//! text of an embedded `` `a <b_>`_ ``. Aliases are followed within the same
//! document, and a chain that comes back on itself resolves to nothing. A label
//! directly above a target with a destination has that destination too
//! ([`rinx_ast::ChainedTargets`]).
//! The text of an embedded `` `text <https://…>`_ `` is an explicit target
//! too, as docutils makes it, so a later `` `text`_ `` links the same URI.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{
    Document, DocumentAnchors, LinkDestination, TargetName, WrittenDestinations, explicit_targets,
};

use crate::{NamesView, ProjectIndex};

/// The targets a named reference written in one document may reach, each
/// mapped to where it leads.
#[derive(Debug, Default)]
pub struct DocumentHyperlinkTargets {
    /// External targets, internal targets (as a `#anchor` URI) and aliases,
    /// together: docutils keeps them in one namespace, so a name that is two
    /// of them is a duplicate.
    explicit: BTreeMap<TargetName, BTreeSet<LinkDestination>>,
    /// The sections, as `#anchor` URIs, by title.
    implicit: BTreeMap<TargetName, BTreeSet<LinkDestination>>,
    /// The explicit target names the document defines more than once, each
    /// of which stands for nothing.
    duplicated: BTreeSet<TargetName>,
    /// The document's path, which a reference to a duplicated name is told
    /// to look in.
    doc_path: String,
}

impl DocumentHyperlinkTargets {
    /// The targets of `doc`: its hyperlink targets and embedded references
    /// wherever they are nested, the internal targets `names` records for it,
    /// and its top-level section titles, each at the id `anchors` gives it.
    #[must_use]
    pub fn collect(doc: &Document, names: NamesView<'_>, anchors: &DocumentAnchors) -> Self {
        let written = WrittenDestinations::of(&explicit_targets(&doc.nodes));
        let mut explicit: BTreeMap<TargetName, BTreeSet<LinkDestination>> = written
            .iter()
            .map(|(name, destination)| (name.clone(), BTreeSet::from([destination.clone()])))
            .collect();
        // An alias the index records for `:ref:` is one written here.
        for (name, doc_path) in names.targets() {
            if doc_path == doc.path && !names.is_alias(name) {
                let anchor = format!("#{}", names.target_anchor(name));
                explicit
                    .entry(name.clone())
                    .or_default()
                    .insert(LinkDestination::Uri(anchor));
            }
        }
        // A label another document defines too is no `:ref:` target, but it
        // is still this document's own, which is all a `name_` asks for.
        for (name, claimants) in names.contested_targets() {
            if claimants.contains(&doc.path) && !explicit.contains_key(name) {
                let anchor = format!("#{}", contested_target_anchor(names.index(), anchors, name));
                explicit
                    .entry(name.clone())
                    .or_default()
                    .insert(LinkDestination::Uri(anchor));
            }
        }

        let implicit = anchors
            .sections_by_title(&doc.nodes)
            .into_iter()
            .map(|(title, ids)| {
                let links = ids
                    .iter()
                    .map(|id| LinkDestination::Uri(format!("#{}", id.as_str())))
                    .collect();
                (title, links)
            })
            .collect();
        Self {
            explicit,
            implicit,
            duplicated: written.duplicated().clone(),
            doc_path: doc.path.clone(),
        }
    }

    /// The document defining `name`, or a name it is an alias of, twice — this
    /// one — which is why a reference to it links nothing. `None` when nothing
    /// is defined twice, so a reference that links nothing misses its target.
    #[must_use]
    pub fn defined_twice_in(&self, name: &TargetName) -> Option<&str> {
        let mut visited = BTreeSet::new();
        let mut current = name;
        while visited.insert(current) {
            if self.duplicated.contains(current) {
                return Some(&self.doc_path);
            }
            match self.explicit.get(current).and_then(only) {
                Some(LinkDestination::Name(next)) => current = next,
                _ => break,
            }
        }
        None
    }

    /// The href a reference to `name` in this document links, following
    /// aliases, or `None` when the document defines no single target of that
    /// name — or an alias chain leads back on itself.
    #[must_use]
    pub fn href(&self, name: &TargetName) -> Option<&str> {
        let mut visited = BTreeSet::new();
        let mut current = name;
        loop {
            if !visited.insert(current) {
                return None;
            }
            match self.destination_of(current)? {
                LinkDestination::Uri(uri) => return Some(uri),
                LinkDestination::Name(next) => current = next,
            }
        }
    }

    /// The href `destination` — written in a reference or a target of this
    /// document — links.
    #[must_use]
    pub fn destination_href<'a>(&'a self, destination: &'a LinkDestination) -> Option<&'a str> {
        match destination {
            LinkDestination::Uri(uri) => Some(uri),
            LinkDestination::Name(name) => self.href(name),
        }
    }

    /// The one destination this document gives `name`: an explicit target's,
    /// else a section's.
    fn destination_of(&self, name: &TargetName) -> Option<&LinkDestination> {
        if self.duplicated.contains(name) {
            return None;
        }
        match self.explicit.get(name) {
            Some(destinations) => only(destinations),
            None => self.implicit.get(name).and_then(only),
        }
    }
}

/// The anchor of a contested target, whose recorded anchor the merge dropped
/// with it: an entity's own `entity-<id>`, else the id `anchors` gives the
/// document's own label.
fn contested_target_anchor(
    index: &ProjectIndex,
    anchors: &DocumentAnchors,
    name: &TargetName,
) -> String {
    index
        .contested_entities
        .keys()
        .find(|id| TargetName::new(id.as_str()) == *name)
        .map_or_else(
            || anchors.target(name).to_string(),
            |id| rinx_ast::entity_anchor(id.as_str()),
        )
}

/// The one destination in `destinations`, or `None` when there are several.
fn only(destinations: &BTreeSet<LinkDestination>) -> Option<&LinkDestination> {
    match destinations.len() {
        1 => destinations.first(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{names_mut, seen};
    use rinx_ast::{Directive, HyperlinkTarget, InlineNode, ListItem, Node};

    fn external(name: &str, uri: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: Some(LinkDestination::Uri(uri.to_string())),
            block: None,
        }
    }

    fn alias(name: &str, of: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: Some(LinkDestination::Name(TargetName::new(of))),
            block: None,
        }
    }

    fn embedded(text: &str, destination: LinkDestination) -> Node {
        Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text(text.to_string())],
            target: HyperlinkTarget::embedded(destination),
            span: None,
        }])
    }

    fn heading(title: &str) -> Node {
        Node::Heading {
            slug: None,
            name: None,
            level: 1,
            text: vec![InlineNode::Text(title.to_string())],
            block: None,
            classes: Vec::new(),
        }
    }

    /// The targets of a document at `page.rst` holding `nodes`, against
    /// `index`.
    fn collect(nodes: Vec<Node>, index: &ProjectIndex) -> DocumentHyperlinkTargets {
        let doc = Document::new("page.rst".to_string(), nodes);
        DocumentHyperlinkTargets::collect(&doc, seen(index), &DocumentAnchors::of(&doc.nodes))
    }

    fn href(targets: &DocumentHyperlinkTargets, name: &str) -> Option<String> {
        targets.href(&TargetName::new(name)).map(str::to_string)
    }

    fn label(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    #[test]
    fn test_href_is_none_for_a_label_its_document_writes_twice() {
        // Given — the analysis contests it, with this document its one
        // claimant, and a section of the same title stands below.
        let mut index = ProjectIndex::default();
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("intro"),
            BTreeSet::from(["page.rst".to_string()]),
        );

        // When
        let targets = collect(
            vec![label("intro"), heading("Intro"), label("intro")],
            &index,
        );

        // Then
        assert_eq!(href(&targets, "intro"), None);
        assert_eq!(
            targets.defined_twice_in(&TargetName::new("intro")),
            Some("page.rst")
        );
    }

    #[test]
    fn test_href_leads_to_the_anchor_a_contested_label_has_on_its_page() {
        // Given — another document defines the label too, so the index holds
        // no anchor for it, and a section here has its plain id.
        let mut index = ProjectIndex::default();
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("setup"),
            BTreeSet::from(["other.rst".to_string(), "page.rst".to_string()]),
        );

        // When
        let targets = collect(vec![heading("Setup"), label("setup")], &index);

        // Then
        assert_eq!(href(&targets, "setup").as_deref(), Some("#setup-1"));
    }

    #[test]
    fn test_defined_twice_in_follows_an_alias_to_the_duplicate() {
        // Given
        let nodes = vec![
            external("ext", "https://a.example"),
            external("ext", "https://b.example"),
            alias("docs", "ext"),
        ];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(href(&targets, "docs"), None);
        assert_eq!(
            targets.defined_twice_in(&TargetName::new("docs")),
            Some("page.rst")
        );
        assert_eq!(targets.defined_twice_in(&TargetName::new("nowhere")), None);
    }

    #[test]
    fn test_href_follows_one_destination_written_twice() {
        // Given
        let nodes = vec![
            external("python", "https://python.org"),
            external("python", "https://python.org"),
        ];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(
            href(&targets, "python").as_deref(),
            Some("https://python.org")
        );
    }

    #[test]
    fn test_collect_finds_an_external_target_nested_in_a_container() {
        // Given
        let nodes = vec![Node::BulletList {
            bullet: '-',
            items: vec![ListItem {
                checkbox: None,
                nodes: vec![external("Python", "https://python.org")],
                block: None,
            }],
            classes: Vec::new(),
        }];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(
            href(&targets, "python").as_deref(),
            Some("https://python.org")
        );
    }

    #[test]
    fn test_collect_anchors_an_internal_target_of_this_document() {
        // Given — a label, and an entity, whose anchor is not its name.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("intro"), "page.rst".to_string());
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("REQ_1"), "page.rst".to_string());
        names_mut(&mut index)
            .target_anchors
            .insert(TargetName::new("REQ_1"), "entity-REQ_1".to_string());

        // When
        let targets = collect(Vec::new(), &index);

        // Then
        assert_eq!(href(&targets, "intro").as_deref(), Some("#intro"));
        assert_eq!(href(&targets, "req_1").as_deref(), Some("#entity-REQ_1"));
    }

    #[test]
    fn test_collect_leaves_out_a_label_of_another_document() {
        // Given — docutils resolves `name_` within its own document; another
        // document's label is what `:ref:` is for.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("constants"), "other.rst".to_string());

        // When
        let targets = collect(Vec::new(), &index);

        // Then
        assert_eq!(href(&targets, "constants"), None);
    }

    #[test]
    fn test_collect_makes_a_section_title_an_implicit_target() {
        // Given
        let nodes = vec![heading("Getting Started")];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then — the heading's own id, as the heading renders it.
        assert_eq!(
            href(&targets, "getting started").as_deref(),
            Some("#getting-started")
        );
    }

    #[test]
    fn test_href_prefers_an_explicit_target_over_a_section_title() {
        // Given
        let nodes = vec![heading("Python"), external("Python", "https://python.org")];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(
            href(&targets, "python").as_deref(),
            Some("https://python.org")
        );
    }

    #[test]
    fn test_href_is_none_for_two_sections_of_one_title() {
        // Given — docutils drops a duplicate implicit name.
        let nodes = vec![heading("Usage"), heading("Usage")];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(href(&targets, "usage"), None);
    }

    #[test]
    fn test_href_is_none_for_a_name_given_two_urls_in_either_order() {
        // Given
        let forwards = vec![
            external("guide", "https://a.org"),
            external("guide", "https://b.org"),
        ];
        let backwards = vec![
            external("guide", "https://b.org"),
            external("guide", "https://a.org"),
        ];

        // When / Then
        for nodes in [forwards, backwards] {
            let targets = collect(nodes, &ProjectIndex::default());
            assert_eq!(href(&targets, "guide"), None);
        }
    }

    #[test]
    fn test_href_is_none_for_a_name_both_external_and_internal() {
        // Given — one namespace for explicit targets, as in docutils.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("guide"), "page.rst".to_string());

        // When
        let targets = collect(vec![external("guide", "https://a.org")], &index);

        // Then
        assert_eq!(href(&targets, "guide"), None);
    }

    #[test]
    fn test_href_accepts_a_name_repeated_with_the_same_url() {
        // Given
        let nodes = vec![
            external("guide", "https://a.org"),
            Node::directive(Directive::SeeAlso {
                body: vec![external("guide", "https://a.org")],
                classes: Vec::new(),
                name: None,
            }),
        ];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(href(&targets, "guide").as_deref(), Some("https://a.org"));
    }

    #[test]
    fn test_href_follows_an_indirect_target() {
        // Given — `tkinter.ttk.rst`'s `.. _Layout: `Layouts`_`.
        let nodes = vec![
            alias("Layout", "Layouts"),
            external("Layouts", "https://tkdocs.com/layouts"),
        ];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(
            href(&targets, "layout").as_deref(),
            Some("https://tkdocs.com/layouts")
        );
    }

    #[test]
    fn test_href_is_none_for_an_alias_cycle() {
        // Given
        let nodes = vec![alias("a", "b"), alias("b", "a")];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(href(&targets, "a"), None);
    }

    #[test]
    fn test_collect_makes_an_embedded_references_text_a_target() {
        // Given — `` `Python <https://python.org>`_ ``, later `Python`_.
        let nodes = vec![embedded(
            "Python",
            LinkDestination::Uri("https://python.org".to_string()),
        )];

        // When
        let targets = collect(nodes, &ProjectIndex::default());

        // Then
        assert_eq!(
            href(&targets, "python").as_deref(),
            Some("https://python.org")
        );
    }

    #[test]
    fn test_destination_href_resolves_an_alias_within_the_document() {
        // Given — `` `isolation <interp-isolation_>`_ `` in
        // `concurrent.interpreters.rst`, naming a label of the same page.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("interp-isolation"), "page.rst".to_string());
        let targets = collect(Vec::new(), &index);
        let destination = LinkDestination::Name(TargetName::new("interp-isolation"));

        // When / Then
        assert_eq!(
            targets.destination_href(&destination),
            Some("#interp-isolation")
        );
        assert_eq!(
            targets.destination_href(&LinkDestination::Uri("#usage".to_string())),
            Some("#usage")
        );
    }

    #[test]
    fn test_collect_keeps_this_documents_label_when_another_document_defines_it_too() {
        // Given — `setup` contested between this page and another.
        let mut index = ProjectIndex::default();
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("setup"),
            BTreeSet::from(["page.rst".to_string(), "other.rst".to_string()]),
        );

        // When
        let targets = collect(Vec::new(), &index);

        // Then — `setup`_ still reaches this page's own label.
        assert_eq!(href(&targets, "setup").as_deref(), Some("#setup"));
    }

    #[test]
    fn test_collect_leaves_out_a_contested_label_this_document_does_not_claim() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("setup"),
            BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]),
        );

        // When
        let targets = collect(Vec::new(), &index);

        // Then
        assert_eq!(href(&targets, "setup"), None);
    }
}
