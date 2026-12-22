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
//! document, and a chain that comes back on itself resolves to nothing.
//! The text of an embedded `` `text <https://…>`_ `` is an explicit target
//! too, as docutils makes it, so a later `` `text`_ `` links the same URI.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{
    Document, DocumentAnchors, ExplicitTargetKind, LinkDestination, Node, NonEmptyVector,
    TargetName, duplicate_explicit_targets, explicit_targets, inline_plain_text,
};
use rinx_index::ProjectIndex;

use crate::BrokenLinkKind;

/// The targets a named reference written in one document may reach, each
/// mapped to where it leads.
#[derive(Debug, Default)]
pub(crate) struct DocumentHyperlinkTargets {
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
    /// wherever they are nested, the internal targets `index` records for it,
    /// and its top-level section titles, each at the id `anchors` gives it.
    pub(crate) fn collect(doc: &Document, index: &ProjectIndex, anchors: &DocumentAnchors) -> Self {
        let mut explicit = written_link_targets(doc);
        for (name, doc_path) in &index.targets {
            if *doc_path == doc.path {
                let anchor = format!("#{}", index.target_anchor(name));
                explicit
                    .entry(name.clone())
                    .or_default()
                    .insert(LinkDestination::Uri(anchor));
            }
        }
        // A label another document defines too is no `:ref:` target, but it
        // is still this document's own, which is all a `name_` asks for.
        for (name, claimants) in &index.ambiguous_definitions.targets {
            if claimants.contains(&doc.path) {
                let anchor = format!("#{}", contested_target_anchor(index, anchors, name));
                explicit
                    .entry(name.clone())
                    .or_default()
                    .insert(LinkDestination::Uri(anchor));
            }
        }

        let mut implicit: BTreeMap<TargetName, BTreeSet<LinkDestination>> = BTreeMap::new();
        for (node_index, id) in anchors.sections() {
            if let Some(Node::Heading { text, .. }) = doc.nodes.get(*node_index) {
                implicit
                    .entry(TargetName::new(&inline_plain_text(text)))
                    .or_default()
                    .insert(LinkDestination::Uri(format!("#{}", id.as_str())));
            }
        }
        let duplicated = duplicate_explicit_targets(&explicit_targets(&doc.nodes))
            .into_keys()
            .cloned()
            .collect();
        Self {
            explicit,
            implicit,
            duplicated,
            doc_path: doc.path.clone(),
        }
    }

    /// Why a reference to `name` in this document links nothing: an
    /// [`BrokenLinkKind::AmbiguousTarget`] when it, or a name it is an alias
    /// of, is defined twice here — so the author is told the name is
    /// defined twice, not that it is missing — else a plain broken
    /// [`BrokenLinkKind::Hyperlink`].
    pub(crate) fn missed(&self, name: &TargetName) -> BrokenLinkKind {
        let mut visited = BTreeSet::new();
        let mut current = name;
        while visited.insert(current) {
            if self.duplicated.contains(current) {
                return BrokenLinkKind::AmbiguousTarget {
                    documents: vec![self.doc_path.clone()],
                };
            }
            match self.explicit.get(current).and_then(only) {
                Some(LinkDestination::Name(next)) => current = next,
                _ => break,
            }
        }
        BrokenLinkKind::Hyperlink
    }

    /// The href a reference to `name` in this document links, following
    /// aliases, or `None` when the document defines no single target of that
    /// name — or an alias chain leads back on itself.
    pub(crate) fn href(&self, name: &TargetName) -> Option<&str> {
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
    pub(crate) fn destination_href<'a>(
        &'a self,
        destination: &'a LinkDestination,
    ) -> Option<&'a str> {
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

/// The destinations `doc` gives names in its own text: its targets with a
/// destination (a URI or an alias), wherever they are nested, and the text
/// of each embedded `` `text <destination>`_ ``.
pub(crate) fn written_link_targets(
    doc: &Document,
) -> BTreeMap<TargetName, BTreeSet<LinkDestination>> {
    let mut written: BTreeMap<TargetName, BTreeSet<LinkDestination>> = BTreeMap::new();
    for target in explicit_targets(&doc.nodes) {
        if let ExplicitTargetKind::Destination(destination) = target.kind {
            written
                .entry(target.name)
                .or_default()
                .insert(destination.clone());
        }
    }
    written
}

/// The names a reference to `name` passes through in a document giving the
/// `written` destinations: `name`, then each alias it leads on to, ending at
/// the first name the document's text gives no destination — which only an
/// internal target or a section can then stand for. `None` where it leads
/// to a URI, to a name given several destinations, or round a cycle.
pub(crate) fn alias_chain(
    written: &BTreeMap<TargetName, BTreeSet<LinkDestination>>,
    name: &TargetName,
) -> Option<NonEmptyVector<TargetName>> {
    let mut chain = vec![name.clone()];
    loop {
        let current = chain.last()?;
        let Some(destinations) = written.get(current) else {
            return NonEmptyVector::try_from(chain).ok();
        };
        match only(destinations)? {
            LinkDestination::Uri(_) => return None,
            LinkDestination::Name(next) if chain.contains(next) => return None,
            LinkDestination::Name(next) => chain.push(next.clone()),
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
        .ambiguous_definitions
        .entities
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
    use rinx_ast::{Directive, HyperlinkTarget, InlineNode, ListItem};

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

    /// The chain from `name` through `nodes`' own destinations, as strings.
    fn chain_of(nodes: Vec<Node>, name: &str) -> Option<Vec<String>> {
        let doc = Document::new("page.rst".to_string(), nodes);
        let chain = alias_chain(&written_link_targets(&doc), &TargetName::new(name))?;
        Some(
            chain
                .as_slice()
                .iter()
                .map(|n| n.as_str().to_string())
                .collect(),
        )
    }

    #[test]
    fn test_written_link_targets_reads_targets_and_embedded_references() {
        // Given
        let doc = Document::new(
            "page.rst".to_string(),
            vec![
                external("python", "https://python.org"),
                alias("docs", "install"),
                embedded("Guide", LinkDestination::Name(TargetName::new("install"))),
            ],
        );

        // When
        let written = written_link_targets(&doc);

        // Then
        let names: Vec<&str> = written.keys().map(TargetName::as_str).collect();
        assert_eq!(names, ["docs", "guide", "python"]);
    }

    #[test]
    fn test_alias_chain_ends_at_the_first_name_the_text_gives_no_destination() {
        // When / Then
        assert_eq!(
            chain_of(vec![], "install"),
            Some(vec!["install".to_string()])
        );
        assert_eq!(
            chain_of(
                vec![alias("docs", "guide"), alias("guide", "install")],
                "docs"
            ),
            Some(vec![
                "docs".to_string(),
                "guide".to_string(),
                "install".to_string()
            ])
        );
    }

    #[test]
    fn test_alias_chain_is_none_for_a_uri_a_duplicate_or_a_cycle() {
        // When / Then
        assert_eq!(
            chain_of(vec![external("python", "https://python.org")], "python"),
            None
        );
        assert_eq!(
            chain_of(vec![alias("docs", "a"), alias("docs", "b")], "docs"),
            None
        );
        assert_eq!(
            chain_of(vec![alias("loop", "back"), alias("back", "loop")], "loop"),
            None
        );
    }

    fn embedded(text: &str, destination: LinkDestination) -> Node {
        Node::paragraph(vec![InlineNode::Hyperlink {
            text: text.to_string(),
            target: HyperlinkTarget::Embedded(destination),
            span: None,
        }])
    }

    fn heading(title: &str) -> Node {
        Node::Heading {
            level: 1,
            text: vec![InlineNode::Text(title.to_string())],
            block: None,
        }
    }

    /// The targets of a document at `page.rst` holding `nodes`, against
    /// `index`.
    fn collect(nodes: Vec<Node>, index: &ProjectIndex) -> DocumentHyperlinkTargets {
        let doc = Document::new("page.rst".to_string(), nodes);
        DocumentHyperlinkTargets::collect(&doc, index, &DocumentAnchors::of(&doc.nodes))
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
        index.ambiguous_definitions.targets.insert(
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
            targets.missed(&TargetName::new("intro")),
            BrokenLinkKind::AmbiguousTarget {
                documents: vec!["page.rst".to_string()]
            }
        );
    }

    #[test]
    fn test_href_leads_to_the_anchor_a_contested_label_has_on_its_page() {
        // Given — another document defines the label too, so the index holds
        // no anchor for it, and a section here has its plain id.
        let mut index = ProjectIndex::default();
        index.ambiguous_definitions.targets.insert(
            TargetName::new("setup"),
            BTreeSet::from(["other.rst".to_string(), "page.rst".to_string()]),
        );

        // When
        let targets = collect(vec![heading("Setup"), label("setup")], &index);

        // Then
        assert_eq!(href(&targets, "setup").as_deref(), Some("#setup-1"));
    }

    #[test]
    fn test_missed_names_the_duplicate_an_alias_leads_to() {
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
        assert!(matches!(
            targets.missed(&TargetName::new("docs")),
            BrokenLinkKind::AmbiguousTarget { .. }
        ));
        assert_eq!(
            targets.missed(&TargetName::new("nowhere")),
            BrokenLinkKind::Hyperlink
        );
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
                nodes: vec![external("Python", "https://python.org")],
                block: None,
            }],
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
        index
            .targets
            .insert(TargetName::new("intro"), "page.rst".to_string());
        index
            .targets
            .insert(TargetName::new("REQ_1"), "page.rst".to_string());
        index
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
        index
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
        index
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
        index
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
        index.ambiguous_definitions.targets.insert(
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
        index.ambiguous_definitions.targets.insert(
            TargetName::new("setup"),
            BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]),
        );

        // When
        let targets = collect(Vec::new(), &index);

        // Then
        assert_eq!(href(&targets, "setup"), None);
    }
}
