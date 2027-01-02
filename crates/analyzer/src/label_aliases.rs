//! Recording the aliases of a document's labels and sections as `:ref:`
//! targets of their own.
//!
//! Sphinx's standard domain makes every explicit target of a document a
//! label. For an indirect one — `.. _docs: install_`, a `.. _docs:` directly
//! above it, or the text of an embedded `` `docs <install_>`_ `` — it is the
//! label of what the target leads to in the end, with that element's title
//! and number. One leading to a URL is no label at all.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{
    DocumentAnchors, ExplicitTargetKind, LinkDestination, Node, SectionId, TargetName,
    WrittenDestinations, explicit_targets, visible_title,
};
use rinx_index::{AliasedTarget, DefinedNames, NumrefSubject, NumrefTarget};

/// Records every alias `nodes`, the document at `doc_path`, define of one of
/// their own labels or sections, with the anchor, title and `:numref:`
/// subject `index` already holds for what it stands for.
///
/// An alias defined twice is contested, as a label is
/// (`docs/decisions/039-duplicate-definitions.md`).
pub(super) fn index_label_aliases(
    nodes: &[Node],
    anchors: &DocumentAnchors,
    doc_path: &str,
    names: &mut DefinedNames,
) {
    let targets = explicit_targets(nodes);
    let written = WrittenDestinations::of(&targets);
    let labels: BTreeSet<&TargetName> = targets
        .iter()
        .filter(|target| {
            matches!(
                target.kind,
                ExplicitTargetKind::Internal
                    | ExplicitTargetKind::Inline
                    | ExplicitTargetKind::Entity
            )
        })
        .map(|target| &target.name)
        .collect();
    let sections = anchors.sections_by_title(nodes);
    let titles = section_titles(nodes, anchors);
    for target in &targets {
        let Some(LinkDestination::Name(next)) = target.destination() else {
            continue;
        };
        let Some(chain) = written.alias_chain(next) else {
            continue;
        };
        let Some(last) = chain.as_slice().last() else {
            continue;
        };
        let aliased = if labels.contains(last) {
            AliasedTarget::Label(last.clone())
        } else {
            match sections.get(last).map(Vec::as_slice) {
                Some([id]) => AliasedTarget::Section(id.clone()),
                _ => continue,
            }
        };
        if written.duplicated().contains(&target.name) {
            names
                .ambiguous_definitions
                .targets
                .entry(target.name.clone())
                .or_default()
                .insert(doc_path.to_string());
        } else {
            record_alias(&target.name, aliased, &titles, doc_path, names);
        }
    }
}

/// Records `alias`, defined in the document at `doc_path`, as a target
/// standing for `aliased`. `titles` are those of the document's sections.
fn record_alias(
    alias: &TargetName,
    aliased: AliasedTarget,
    titles: &BTreeMap<&SectionId, String>,
    doc_path: &str,
    names: &mut DefinedNames,
) {
    let (anchor, title, subject) = match &aliased {
        AliasedTarget::Label(label) => (
            names.target_anchor(label).to_string(),
            names.target_titles.get(label).cloned(),
            names.numref_targets.get(label).cloned(),
        ),
        AliasedTarget::Section(id) => (
            id.as_str().to_string(),
            titles.get(id).cloned(),
            Some(NumrefTarget {
                doc_path: doc_path.to_string(),
                subject: NumrefSubject::Section(id.clone()),
            }),
        ),
    };
    names.targets.insert(alias.clone(), doc_path.to_string());
    names.target_anchors.insert(alias.clone(), anchor);
    if let Some(title) = title {
        names.target_titles.insert(alias.clone(), title);
    }
    if let Some(subject) = subject {
        names.numref_targets.insert(alias.clone(), subject);
    }
    names.target_aliases.insert(alias.clone(), aliased);
}

/// The title of each section of `nodes`, a document's, that shows one, by its id.
fn section_titles<'a>(
    nodes: &'a [Node],
    anchors: &'a DocumentAnchors,
) -> BTreeMap<&'a SectionId, String> {
    let headings = anchors.section_headings(nodes).into_iter();
    headings
        .filter_map(|(heading, id)| match heading {
            Node::Heading { text, .. } => visible_title(text).map(|title| (id, title)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_of;
    use rinx_index::ProjectIndex;

    /// The index of the document `page.rst` written as `source`.
    fn index_of(source: &str) -> ProjectIndex {
        let parsed = rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default());
        crate::analyze(&parsed.document)
    }

    fn name(name: &str) -> TargetName {
        TargetName::new(name)
    }

    #[test]
    fn test_index_label_aliases_records_each_spelling_of_an_alias() {
        // Given
        let index = index_of(
            "`guide <install_>`_\n\n.. _chained:\n.. _docs: install_\n\n\
             .. _twice: docs_\n\n.. _install:\n\nInstalling\n----------\n",
        );

        // When / Then
        for alias in ["guide", "chained", "docs", "twice"] {
            let alias = name(alias);
            assert_eq!(names_of(&index).targets[&alias], "page.rst");
            assert_eq!(names_of(&index).target_anchor(&alias), "install");
            assert_eq!(names_of(&index).target_titles[&alias], "Installing");
            assert_eq!(
                names_of(&index).numref_targets[&alias],
                names_of(&index).numref_targets[&name("install")]
            );
            assert_eq!(
                names_of(&index).target_aliases[&alias],
                AliasedTarget::Label(name("install"))
            );
        }
        assert!(
            !names_of(&index)
                .target_aliases
                .contains_key(&name("install"))
        );
    }

    #[test]
    fn test_index_label_aliases_leads_an_alias_of_a_title_to_its_section() {
        // Given
        let index = index_of(".. _docs: `Getting Started`_\n\nGetting Started\n---------------\n");

        // When / Then
        let id = rinx_ast::SectionId::from_title("Getting Started");
        assert_eq!(
            names_of(&index).target_anchor(&name("docs")),
            "getting-started"
        );
        assert_eq!(
            names_of(&index).target_titles[&name("docs")],
            "Getting Started"
        );
        assert_eq!(
            names_of(&index).numref_targets[&name("docs")].subject,
            NumrefSubject::Section(id.clone())
        );
        assert_eq!(
            names_of(&index).target_aliases[&name("docs")],
            AliasedTarget::Section(id)
        );
    }

    #[test]
    fn test_index_label_aliases_leads_an_alias_to_an_untitled_label() {
        // Given
        let index = index_of(".. _docs: note_\n\n.. _note:\n\nText.\n");

        // When / Then
        assert_eq!(names_of(&index).target_anchor(&name("docs")), "note");
        assert!(!names_of(&index).target_titles.contains_key(&name("docs")));
        assert!(!names_of(&index).numref_targets.contains_key(&name("docs")));
    }

    #[test]
    fn test_index_label_aliases_leaves_out_what_leads_nowhere_in_the_document() {
        // Given — to a URL, chained and through an alias, to nothing, and to
        // a title two sections have
        let index = index_of(
            ".. _a:\n.. _b: https://b.example\n\n.. _c:\n.. _d: b_\n\n.. _e: missing_\n\n\
             .. _f: Usage_\n\nUsage\n-----\n\nUsage\n-----\n",
        );

        // When / Then
        assert!(names_of(&index).targets.is_empty());
        assert!(names_of(&index).target_aliases.is_empty());
    }

    #[test]
    fn test_index_label_aliases_contests_an_alias_defined_twice() {
        // Given
        let index = index_of(".. _docs: a_\n.. _docs: b_\n\n.. _a:\n\nText.\n\n.. _b:\n\nText.\n");

        // When / Then
        assert!(!names_of(&index).targets.contains_key(&name("docs")));
        assert!(names_of(&index).ambiguous_definitions.targets[&name("docs")].contains("page.rst"));
    }

    #[test]
    fn test_section_titles_leave_out_a_section_whose_title_shows_no_text() {
        // Given
        let source = ".. |logo| image:: a.png\n   :alt:\n\n|logo|\n======\n";
        let ctx = rinx_parser::ParseCtx::default();
        let nodes = rinx_parser::parse("page.rst", source, &ctx).document.nodes;
        let anchors = DocumentAnchors::of(&nodes);

        // When
        let titles = section_titles(&nodes, &anchors);

        // Then
        assert!(titles.is_empty(), "{titles:?}");
    }

    #[test]
    fn test_section_titles_are_by_id_and_include_those_in_objects() {
        // Given
        let source = "Two\n===\n\n.. py:class:: K\n\n   Two\n   ---\n";
        let ctx = rinx_parser::ParseCtx::default();
        let nodes = rinx_parser::parse("page.rst", source, &ctx).document.nodes;
        let anchors = DocumentAnchors::of(&nodes);

        // When
        let titles = section_titles(&nodes, &anchors);

        // Then
        let ids: Vec<&str> = titles.keys().map(|id| id.as_str()).collect();
        assert_eq!(ids, ["two", "two-1"]);
        assert!(titles.values().all(|title| title == "Two"));
    }
}
