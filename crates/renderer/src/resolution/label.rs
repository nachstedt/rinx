//! Resolving the name of a label: what `:ref:` and `:numref:` name. The search is
//! that of [`super::search`].

use rinx_ast::{InventorySelector, SourceFormat, TargetName};
use rinx_index::{
    LABEL_TYPE, Label, NameLookup, NamesView, SearchStep, SpecialPage, relative_doc_href,
};

use super::search::{
    Found, FullName, LABEL_ROLE, Lookup, search, unless_in_another_namespace, way_by_role,
};
use super::{ExternalHit, InventoryEntryTypes, resolve_external, unresolved_kind};
use crate::BrokenLinkKind;

/// What a `:ref:` label resolved to.
pub(crate) enum LabelResolution<'a> {
    /// A label a document of this site defines, and the prefix that led to it.
    Local(Label<'a>, Option<&'a str>),
    /// A page the build writes that no document is.
    SpecialPage(SpecialPage),
    /// A label another site's inventory lists.
    External(ExternalHit<'a>),
    /// Nothing the reference may link to; why.
    Unresolved(BrokenLinkKind),
}

/// What a name finds in one step of the search for a label.
enum InStep<'a> {
    /// With the prefix that led there.
    Label(NameLookup<'a, Label<'a>>, Option<&'a str>),
    SpecialPage(SpecialPage),
}

/// What `lookup` finds.
fn in_step<'a>(names: NamesView<'a>, lookup: Lookup<'a, '_>) -> Option<InStep<'a>> {
    let Lookup { step, name, prefix } = lookup;
    let name = TargetName::new(name);
    // A page the build writes that no document is (`genindex`, and the module
    // index where enabled): the site's, so ahead of what other projects
    // define, but behind a label of the namespace.
    if step.is_own()
        && let Some(page) = names.special_page(&name)
    {
        return Some(InStep::SpecialPage(page));
    }
    let found = step.label(&name);
    (!found.is_missing()).then_some(InStep::Label(found, prefix))
}

/// Resolves the label `target` as a `:ref:` does.
pub(crate) fn resolve_label<'a>(
    names: NamesView<'a>,
    target: &str,
    selector: &InventorySelector,
) -> LabelResolution<'a> {
    let entry_types = InventoryEntryTypes::only(LABEL_TYPE);
    let found = search(
        names,
        target,
        selector,
        |lookup| in_step(names, lookup),
        || resolve_external(names.index(), &entry_types, target, selector),
    );
    match found {
        Found::InSite(InStep::SpecialPage(page)) => LabelResolution::SpecialPage(page),
        Found::InSite(InStep::Label(NameLookup::Defined(label), prefix)) => {
            LabelResolution::Local(label, prefix)
        }
        Found::InSite(InStep::Label(NameLookup::Contested(documents), _)) => {
            LabelResolution::Unresolved(ambiguous(documents))
        }
        Found::External(hit) => LabelResolution::External(hit),
        Found::InSite(InStep::Label(NameLookup::Missing, _)) | Found::Nothing => {
            LabelResolution::Unresolved(missed_label(names, &entry_types, target, selector))
        }
    }
}

/// What a `:ref:` to `target` is reported as that leads nowhere.
fn missed_label(
    names: NamesView<'_>,
    entry_types: &InventoryEntryTypes,
    target: &str,
    selector: &InventorySelector,
) -> BrokenLinkKind {
    unless_in_another_namespace(
        names,
        selector,
        BrokenLinkKind::Reference,
        |step| full_name_of_label(step, target, |_| true),
        // No way by a label is written as a role.
        |prefix, found| way_by_role("ref", target, SourceFormat::Rst, prefix, found),
    )
    .unwrap_or_else(|missed| unresolved_kind(names.index(), entry_types, target, selector, missed))
}

/// The label `target` that `step` has, if it `is_meant`.
pub(crate) fn full_name_of_label(
    step: SearchStep<'_>,
    target: &str,
    is_meant: impl Fn(Label<'_>) -> bool,
) -> Vec<FullName> {
    let label = step.label(&TargetName::new(target)).defined();
    let label = label.filter(|label| is_meant(*label));
    label
        .map(|_| FullName::new(LABEL_TYPE, LABEL_ROLE, target))
        .into_iter()
        .collect()
}

/// The kind of a reference to a name that all of `documents` define.
pub(crate) fn ambiguous<D: Into<String>>(documents: impl IntoIterator<Item = D>) -> BrokenLinkKind {
    BrokenLinkKind::AmbiguousTarget {
        documents: documents.into_iter().map(Into::into).collect(),
    }
}

/// The href a page at `doc_path` links `label` by.
pub(crate) fn label_href(label: Label<'_>, doc_path: &str) -> String {
    let page = relative_doc_href(label.doc_path(), doc_path);
    format!("{page}#{}", label.anchor())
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
            LabelResolution::Local(label, _) => label.doc_path().to_string(),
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
