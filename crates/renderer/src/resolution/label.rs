//! Resolving the name of a label: the one search behind `:ref:`, `:numref:`,
//! `:any:` and the links of Markdown.
//!
//! # Search order
//!
//! 1. The name as it is written: among the labels of the document's own
//!    namespace, then, if `unprefixed_types` lists labels, among those of the
//!    others, then in the inventories. So a label that merely contains a colon
//!    still resolves.
//! 2. What follows a prefix (`extdocs:installation`): in the namespace called
//!    so, or else in the inventory. No site has both.
//!
//! `:external:` leaves the own namespace out of both, and searches the labels of
//! every other one, whatever is listed. They come before the inventories, as
//! they are in this site. `:external+name:` searches the namespace or inventory
//! `name` alone.
//!
//! Where several namespaces have the name, none is chosen: only inventories have
//! an order that an author wrote.

use rinx_ast::{InventorySelector, TargetName};
use rinx_index::{LABEL_TYPE, Label, LabelLookup, NamesView, SpecialPage, relative_doc_href};

use super::external::how_to_prefix;
use super::{ExternalHit, InventoryEntryTypes, resolve_external, unresolved_kind};
use crate::BrokenLinkKind;
use crate::broken_link::UnprefixedListing;

/// What a `:ref:` label resolved to.
pub(crate) enum LabelResolution<'a> {
    /// A label a document of this site defines.
    Local(Label<'a>),
    /// A page the build writes that no document is.
    SpecialPage(SpecialPage),
    /// A label another site's inventory lists.
    External(ExternalHit<'a>),
    /// Nothing the reference may link to; why.
    Unresolved(BrokenLinkKind),
}

/// Resolves the label `target` as a `:ref:` does.
pub(crate) fn resolve_label<'a>(
    names: NamesView<'a>,
    target: &str,
    selector: &InventorySelector,
) -> LabelResolution<'a> {
    let name = TargetName::new(target);
    // A page the build writes that no document is (`genindex`, and the module
    // index where enabled): the site's, so ahead of what other projects
    // define, but behind a label of the namespace.
    if selector.allows_local()
        && let Some(page) = names.special_page(&name)
    {
        return LabelResolution::SpecialPage(page);
    }
    let as_written = match selector {
        InventorySelector::Any => names.find_label(&name),
        InventorySelector::ExternalOnly => names.find_label_elsewhere(&name),
        InventorySelector::Named(prefix) => names
            .find_label_in(prefix.as_str(), &name)
            .unwrap_or(LabelLookup::Missing),
    };
    // One that is defined twice is not looked up in an inventory: this site does
    // have it, and a link elsewhere would hide that.
    if let Some(found) = as_resolved(as_written) {
        return found;
    }
    let entry_types = InventoryEntryTypes::only(LABEL_TYPE);
    if let Some(hit) = resolve_external(names.index(), &entry_types, target, selector) {
        return LabelResolution::External(hit);
    }
    as_resolved(label_behind_prefix(names, target, selector)).unwrap_or_else(|| {
        let missed = BrokenLinkKind::Reference;
        let role = "external:ref";
        LabelResolution::Unresolved(unresolved_label_kind(
            names,
            &entry_types,
            target,
            selector,
            missed,
            role,
        ))
    })
}

/// What `lookup` found as a resolution, or `None` if nothing.
fn as_resolved(lookup: LabelLookup<'_>) -> Option<LabelResolution<'_>> {
    Some(match lookup {
        LabelLookup::Defined(label) => LabelResolution::Local(label),
        LabelLookup::Contested(documents) => LabelResolution::Unresolved(ambiguous(documents)),
        LabelLookup::Missing => return None,
    })
}

/// The kind of a reference to a name that all of `documents` define.
pub(crate) fn ambiguous<D: Into<String>>(documents: impl IntoIterator<Item = D>) -> BrokenLinkKind {
    BrokenLinkKind::AmbiguousTarget {
        documents: documents.into_iter().map(Into::into).collect(),
    }
}

/// What the label `target` leads to in the namespace it names in front
/// (`extdocs:installation`).
pub(crate) fn label_behind_prefix<'a>(
    names: NamesView<'a>,
    target: &str,
    selector: &InventorySelector,
) -> LabelLookup<'a> {
    let found = target.split_once(':').and_then(|(prefix, name)| {
        let allowed = match selector {
            InventorySelector::Any => true,
            InventorySelector::ExternalOnly => !names.is_called(prefix),
            InventorySelector::Named(_) => false,
        };
        let name = TargetName::new(name);
        allowed.then(|| names.find_label_in(prefix, &name))?
    });
    found.unwrap_or(LabelLookup::Missing)
}

/// The href a page at `doc_path` links `label` by.
pub(crate) fn label_href(label: Label<'_>, doc_path: &str) -> String {
    let page = relative_doc_href(label.doc_path(), doc_path);
    format!("{page}#{}", label.anchor())
}

/// `target`, which led to `label`, without the prefix it may have: what a link
/// shows to a label with no title.
pub(crate) fn without_namespace<'t>(target: &'t str, label: Label<'_>) -> &'t str {
    let name = target.strip_prefix('#').unwrap_or(target);
    if TargetName::new(name) == *label.name() {
        return target;
    }
    target.split_once(':').map_or(target, |(_, name)| name)
}

/// What an unresolved reference to `target`, which may be a label, is reported
/// as: [`unresolved_kind`], unless another namespace has it. `external_role` is
/// the role that finds it without a prefix, where that namespace has no name.
pub(crate) fn unresolved_label_kind(
    names: NamesView<'_>,
    entry_types: &InventoryEntryTypes,
    target: &str,
    selector: &InventorySelector,
    missed: BrokenLinkKind,
    external_role: &str,
) -> BrokenLinkKind {
    match selector {
        InventorySelector::Any => {
            let to_unnamed = || format!("write it with the role '{external_role}'");
            unless_in_another_namespace(names, target, missed, |_| true, how_to_prefix, to_unnamed)
                .unwrap_or_else(|missed| {
                    unresolved_kind(names.index(), entry_types, target, selector, missed)
                })
        }
        InventorySelector::Named(name) if names.index().has_namespace(name.as_str()) => missed,
        InventorySelector::ExternalOnly | InventorySelector::Named(_) => {
            unresolved_kind(names.index(), entry_types, target, selector, missed)
        }
    }
}

/// That another namespace has the label `target`, if it `is_meant`, though not
/// under that name from here; or else `missed`, as an error.
///
/// `to_prefix` says what to write to reach the label of a name in the namespace
/// of a name, and `to_unnamed` what to do for one whose namespace has none.
pub(crate) fn unless_in_another_namespace(
    names: NamesView<'_>,
    target: &str,
    missed: BrokenLinkKind,
    is_meant: impl Fn(Label<'_>) -> bool,
    to_prefix: impl Fn(&str, &str) -> String,
    to_unnamed: impl Fn() -> String,
) -> Result<BrokenLinkKind, BrokenLinkKind> {
    let name = TargetName::new(target);
    let elsewhere = names.labels_elsewhere(&name);
    let (namespaces, ways): (Vec<String>, Vec<String>) = elsewhere
        .filter(|(_, label)| is_meant(*label))
        .map(|(namespace, _)| match namespace.name() {
            Some(prefix) => (
                format!("the namespace '{prefix}'"),
                to_prefix(prefix, target),
            ),
            None => ("the namespace without a name".to_string(), to_unnamed()),
        })
        .unzip();
    if ways.is_empty() {
        return Err(missed);
    }
    // Listing the type would only make several definitions clash, which may also
    // be those of a namespace that no prefix reaches the label in.
    let is_defined_once = matches!(names.find_label_elsewhere(&name), LabelLookup::Defined(_));
    let how_to_allow =
        is_defined_once.then(|| names.index().unprefixed_types.how_to_allow(LABEL_TYPE));
    Ok(BrokenLinkKind::Unprefixed {
        missed: Box::new(missed),
        listing: UnprefixedListing {
            found_in: namespaces.join(" and "),
            is_in_several: ways.len() > 1,
            entry_type: LABEL_TYPE.to_string(),
            how_to_prefix: ways.join(", or "),
            how_to_allow,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{index_linking_into_python, labels_in, namespace};
    use rinx_inventory::InventoryName;

    /// What `target` leads to from the namespace `a`.
    fn resolved(
        index: &rinx_index::ProjectIndex,
        target: &str,
        selector: &InventorySelector,
    ) -> String {
        let of = namespace("a");
        match resolve_label(index.names_seen_from(&of), target, selector) {
            LabelResolution::Local(label) => label.doc_path().to_string(),
            LabelResolution::SpecialPage(page) => page.path.to_string(),
            LabelResolution::External(hit) => hit.href(""),
            LabelResolution::Unresolved(BrokenLinkKind::AmbiguousTarget { documents }) => {
                format!("one of {}", documents.join(", "))
            }
            LabelResolution::Unresolved(BrokenLinkKind::Unprefixed { listing, .. }) => {
                listing.how_to_prefix
            }
            LabelResolution::Unresolved(_) => "nothing".to_string(),
        }
    }

    fn named(name: &str) -> InventorySelector {
        InventorySelector::Named(InventoryName::new(name).unwrap())
    }

    /// Labels of three namespaces, and the inventory `python`.
    fn index(listed: &[&str]) -> rinx_index::ProjectIndex {
        let mut index = labels_in(
            listed,
            &[
                ("a", "a.rst", "both"),
                ("a", "a.rst", "b:colon"),
                ("b", "b.rst", "both"),
                ("b", "b.rst", "colon"),
                ("b", "b.rst", "only-b"),
                ("b", "b.rst", "search"),
                ("b", "b.rst", "twice"),
                ("c", "c.rst", "twice"),
                ("b", "b.rst", "half"),
                ("c", "c.rst", "half"),
                ("c", "c2.rst", "half"),
                ("b", "b.rst", "tut-intro"),
            ],
        );
        index.external_inventories = index_linking_into_python().external_inventories;
        index.search = true;
        index
    }

    const PYTHON: &str = "https://docs.python.org/3/tutorial/introduction.html#tut-intro";

    #[test]
    fn test_resolve_label_without_a_listed_type_finds_others_by_their_prefix() {
        // Given
        let index = index(&[]);

        // When / Then
        for (target, expected) in [
            ("both", "a.rst"),
            ("b:both", "b.rst"),
            ("a:both", "a.rst"),
            ("b:colon", "a.rst"),
            ("only-b", "write 'b:only-b'"),
            ("twice", "write 'b:twice', or write 'c:twice'"),
            ("c:twice", "c.rst"),
            ("search", "search.html"),
            ("b:search", "b.rst"),
            ("b:missing", "nothing"),
            ("python:tut-intro", PYTHON),
            ("tut-intro", "write 'b:tut-intro'"),
        ] {
            let found = resolved(&index, target, &InventorySelector::Any);
            assert_eq!(found, expected, "{target}");
        }
    }

    #[test]
    fn test_resolve_label_of_a_listed_type_finds_others_without_a_prefix() {
        // Given
        let index = index(&["std:label"]);

        // When / Then
        for (target, expected) in [
            ("both", "one of a.rst, b.rst"),
            ("a:both", "a.rst"),
            ("only-b", "b.rst"),
            ("twice", "one of b.rst, c.rst"),
            ("tut-intro", "b.rst"),
        ] {
            let found = resolved(&index, target, &InventorySelector::Any);
            assert_eq!(found, expected, "{target}");
        }
    }

    #[test]
    fn test_resolve_label_of_external_leaves_the_own_namespace_out() {
        // Given
        let index = index(&[]);
        let external = InventorySelector::ExternalOnly;

        // When / Then
        for (target, selector, expected) in [
            ("both", &external, "b.rst"),
            ("a:both", &external, "nothing"),
            ("b:both", &external, "b.rst"),
            ("twice", &external, "one of b.rst, c.rst"),
            ("tut-intro", &external, "b.rst"),
            ("python:tut-intro", &external, PYTHON),
            ("both", &named("b"), "b.rst"),
            ("both", &named("a"), "a.rst"),
            ("tut-intro", &named("python"), PYTHON),
            ("only-b", &named("c"), "nothing"),
        ] {
            let found = resolved(&index, target, selector);
            assert_eq!(found, expected, "{target} {selector:?}");
        }
    }

    #[test]
    fn test_unresolved_label_kind_names_a_role_where_the_namespace_has_no_name() {
        // Given
        let index = labels_in(&[], &[("", "b.rst", "only-b"), ("a", "a.rst", "x")]);

        // When / Then
        assert_eq!(
            resolved(&index, "only-b", &InventorySelector::Any),
            "write it with the role 'external:ref'"
        );
        assert_eq!(
            resolved(&index, "only-b", &InventorySelector::ExternalOnly),
            "b.rst"
        );
    }

    #[test]
    fn test_unless_in_another_namespace_advises_to_list_the_type_if_that_would_lead_there() {
        // Given
        let index = index(&[]);
        let of = namespace("a");
        let listing = |target| {
            let missed = BrokenLinkKind::Reference;
            let to_prefix = |prefix: &str, name: &str| format!("{prefix}|{name}");
            let names = index.names_seen_from(&of);
            let kind = unless_in_another_namespace(
                names,
                target,
                missed,
                |_| true,
                to_prefix,
                String::new,
            );
            match kind {
                Ok(BrokenLinkKind::Unprefixed { listing, .. }) => Some(listing),
                _ => None,
            }
        };

        // When
        let one = listing("only-b").unwrap();
        let several = listing("twice").unwrap();
        let contested_in_another = listing("half").unwrap();

        // Then
        assert_eq!(one.found_in, "the namespace 'b'");
        assert_eq!(one.how_to_prefix, "b|only-b");
        assert!(one.how_to_allow.unwrap().contains("'std:label'"));
        assert_eq!(several.found_in, "the namespace 'b' and the namespace 'c'");
        assert_eq!(several.how_to_allow, None);
        assert_eq!(contested_in_another.how_to_prefix, "b|half");
        assert_eq!(contested_in_another.how_to_allow, None);
        assert_eq!(listing("missing"), None);
    }

    #[test]
    fn test_without_namespace_keeps_a_colon_of_the_label_itself() {
        // Given
        let index = index(&[]);
        let of = namespace("a");
        let names = index.names_seen_from(&of);
        let any = InventorySelector::Any;
        let label = |target| match resolve_label(names, target, &any) {
            LabelResolution::Local(label) => label,
            _ => panic!("no label {target}"),
        };

        // When / Then
        assert_eq!(without_namespace("B:Colon", label("B:Colon")), "B:Colon");
        assert_eq!(without_namespace("b:Only-B", label("b:Only-B")), "Only-B");
        // A Markdown link hands over its `#` as well
        assert_eq!(without_namespace("#B:Colon", label("B:Colon")), "#B:Colon");
    }

    #[test]
    fn test_label_href_leads_from_the_page_to_the_anchor() {
        // Given
        let index = labels_in(&[], &[("b", "b/c.rst", "x")]);
        let of = namespace("b");
        let names = index.names_seen_from(&of);
        let label = names.own_label(&TargetName::new("x")).unwrap();

        // When / Then
        assert_eq!(label_href(label, "a/d.rst"), "../b/c.html#x");
    }
}
