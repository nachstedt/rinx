//! Resolving a cross-reference against the other sites' inventories the
//! index holds — Sphinx's intersphinx — once no document of this site has
//! defined the target.
//!
//! # Search order
//!
//! Sphinx's `_resolve_reference_detect_inventory`, in two steps:
//!
//! 1. the target exactly as written, in every inventory, in the order the
//!    build declared them — the first inventory listing it wins, so the
//!    order is the author's to choose. Only entries of the types that
//!    [`UnprefixedTypes`](rinx_index::UnprefixedTypes) allows count, unless
//!    the role is an `:external:` one;
//! 2. only if that fails and the target has a `name:` prefix naming a
//!    declared inventory, the rest of the target in that inventory alone.
//!
//! A reference that both miss, but whose target an inventory has under a type
//! that is not allowed, is told so by [`unresolved_kind`].
//!
//! A link that step 2 finds does not show the prefix ([`ExternalHit::shown`]).
//!
//! Step 1 comes first so that a target which merely *contains* a colon
//! (`std:label`-style names are common) still resolves as written.
//!
//! Within one inventory, the entry types a role accepts are tried in order —
//! the same [`ObjectType::role_alias_candidates`] a local lookup uses, plus
//! the one type other sites publish that this build never defines (see
//! [`external_entry_types`]).

use rinx_ast::{InlineNode, InventorySelector, ObjectType, PyObjectType};
use rinx_index::{ExternalInventory, ExternalTarget, LABEL_TYPE, ProjectIndex};

use crate::BrokenLinkKind;
use crate::broken_link::UnprefixedListing;

/// The entry type a `:doc:` is looked up under.
pub(crate) const DOC_ENTRY_TYPE: &str = "std:doc";
/// The entry type a `:term:` is looked up under.
pub(crate) const TERM_ENTRY_TYPE: &str = "std:term";
/// The entry type an `:option:` is looked up under.
pub(crate) const OPTION_ENTRY_TYPE: &str = "std:cmdoption";

/// Which entries of another site's inventory a reference is looked up among.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryEntryTypes {
    /// Those of these types, in the order they are tried.
    Listed(Vec<String>),
    /// Every entry, whatever its type: `:any:`'s.
    Every,
}

impl InventoryEntryTypes {
    /// Those of the one type `entry_type`.
    pub(crate) fn only(entry_type: &str) -> Self {
        Self::Listed(vec![entry_type.to_string()])
    }
}

/// The entries of another site's inventory a reference like `reference` is
/// looked up among — the same types its resolution searches — or `None` for
/// a reference never looked up in one (`:numref:`, `:eq:`, an entity's).
///
/// What an editor completing such a reference offers from an inventory.
#[must_use]
pub fn inventory_entry_types(reference: &InlineNode) -> Option<InventoryEntryTypes> {
    let listed = |entry_type: &str| Some(InventoryEntryTypes::only(entry_type));
    match reference {
        InlineNode::Reference { .. } => listed(LABEL_TYPE),
        InlineNode::DocReference { .. } => listed(DOC_ENTRY_TYPE),
        InlineNode::TermReference { .. } => listed(TERM_ENTRY_TYPE),
        InlineNode::OptionReference { .. } => listed(OPTION_ENTRY_TYPE),
        InlineNode::DomainObjectReference { object_type, .. } => {
            Some(external_entry_types(*object_type))
        }
        InlineNode::AnyReference { .. } => Some(InventoryEntryTypes::Every),
        _ => None,
    }
}

/// A target another site's inventory lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExternalHit<'a> {
    pub inventory: &'a ExternalInventory,
    pub target: &'a ExternalTarget,
    /// Whether the reference named the inventory in front of its target.
    pub by_prefix: bool,
}

impl<'a> ExternalHit<'a> {
    /// What `inventory` lists as `target`, found by that name alone.
    pub(crate) const fn new(inventory: &'a ExternalInventory, target: &'a ExternalTarget) -> Self {
        Self {
            inventory,
            target,
            by_prefix: false,
        }
    }

    /// What a link to this shows, of a role with the text `display` and the
    /// target `written`: `dict()` for `python:dict()`.
    pub(crate) fn shown<'d>(&self, display: &'d str, written: &str) -> &'d str {
        if self.by_prefix {
            without_prefix(display, written, self.inventory.name.as_str())
        } else {
            display
        }
    }

    /// The href a page at `doc_path` links the target by.
    pub(crate) fn href(&self, doc_path: &str) -> String {
        self.inventory.href(self.target, doc_path)
    }

    /// The tooltip Sphinx gives an intersphinx link, naming where it leads:
    /// `(in Python v3.12)`.
    pub(crate) fn tooltip(&self) -> String {
        if self.inventory.version.is_empty() {
            format!("(in {})", self.inventory.project)
        } else {
            format!(
                "(in {} v{})",
                self.inventory.project, self.inventory.version
            )
        }
    }
}

/// `display` without the `prefix:` that led to `written`, as Sphinx shows it
/// (`_create_element_from_result`), but only where the author gave the
/// reference no title of its own. A title that says just what the target does
/// is taken for none, since a role's text does not tell them apart.
///
/// The `()` after a function may be in one alone: `add_function_parentheses`
/// adds it to the display, and none is ever in the target.
fn without_prefix<'d>(display: &'d str, written: &str, prefix: &str) -> &'d str {
    let name = |text: &'d str| text.strip_suffix("()").unwrap_or(text).trim_end();
    if display != written && name(display) != written {
        return display;
    }
    display
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(display)
}

/// Searches the other sites' inventories for `target` among `entry_types`, in
/// the order the module documentation gives — or, for an `:external+name:`
/// role, in the one inventory it names and nowhere else.
///
/// Within one inventory the types are tried in their order. That of
/// [`InventoryEntryTypes::Every`] is sorted, which puts the domains in the
/// alphabetical order Sphinx searches them in for `:any:`; the first hit wins,
/// since intersphinx reports no ambiguity.
pub(crate) fn resolve_external<'a>(
    index: &'a ProjectIndex,
    entry_types: &InventoryEntryTypes,
    target: &str,
    selector: &InventorySelector,
) -> Option<ExternalHit<'a>> {
    if let InventorySelector::Named(name) = selector {
        let found = listing_in(
            inventory_called(index, name.as_str())?,
            entry_types,
            target,
            |_| true,
        );
        return found.map(|(_, hit)| hit);
    }
    search_in_order(index, entry_types, target, |entry_type| {
        !selector.is_any() || index.unprefixed_types.allows(entry_type)
    })
}

/// What a plain Markdown link to `name` finds in the other sites' inventories,
/// in the order the module documentation gives: an entry of any type that
/// [`allows_in_markdown_link`](rinx_index::UnprefixedTypes::allows_in_markdown_link)
/// accepts.
pub(crate) fn resolve_external_link<'a>(
    index: &'a ProjectIndex,
    name: &str,
) -> Option<ExternalHit<'a>> {
    let types = &index.unprefixed_types;
    search_in_order(index, &InventoryEntryTypes::Every, name, |entry_type| {
        types.allows_in_markdown_link(entry_type)
    })
}

/// The two steps of the module documentation, of which the first finds the
/// types that are `allowed`.
fn search_in_order<'a>(
    index: &'a ProjectIndex,
    entry_types: &InventoryEntryTypes,
    target: &str,
    allowed: impl Fn(&str) -> bool,
) -> Option<ExternalHit<'a>> {
    let mut inventories = index.external_inventories.iter();
    inventories
        .find_map(|inventory| listing_in(inventory, entry_types, target, &allowed))
        .map(|(_, hit)| hit)
        .or_else(|| {
            let (name, rest) = target.split_once(':')?;
            let inventory = inventory_called(index, name)?;
            let (_, hit) = listing_in(inventory, entry_types, rest, |_| true)?;
            let by_prefix = true;
            Some(ExternalHit { by_prefix, ..hit })
        })
}

/// The inventory that the site declares as `name`.
fn inventory_called<'a>(index: &'a ProjectIndex, name: &str) -> Option<&'a ExternalInventory> {
    let mut inventories = index.external_inventories.iter();
    inventories.find(|inventory| inventory.name.as_str() == name)
}

/// What `inventory` lists as `name` under the first of `entry_types` that
/// `allowed` accepts, and that type.
fn listing_in<'a>(
    inventory: &'a ExternalInventory,
    entry_types: &InventoryEntryTypes,
    name: &str,
    allowed: impl Fn(&str) -> bool,
) -> Option<(String, ExternalHit<'a>)> {
    let listing = |entry_type: &str| {
        if !allowed(entry_type) {
            return None;
        }
        let target = inventory.lookup(entry_type, name)?;
        Some((entry_type.to_string(), ExternalHit::new(inventory, target)))
    };
    match entry_types {
        InventoryEntryTypes::Listed(types) => types.iter().find_map(|it| listing(it)),
        InventoryEntryTypes::Every => {
            let mut types = inventory.targets.keys();
            types.find_map(|it| listing(it.as_str()))
        }
    }
}

/// What an unresolved reference to `target`, which was looked up among
/// `entry_types`, is reported as: `local` — the kind the role reports anyway —
/// unless there is something more useful to say. The role may name an
/// inventory the build never declared, so that nothing was searched at all, or
/// an inventory may have the target under a type that needs a prefix.
pub(crate) fn unresolved_kind(
    index: &ProjectIndex,
    entry_types: &InventoryEntryTypes,
    target: &str,
    selector: &InventorySelector,
    local: BrokenLinkKind,
) -> BrokenLinkKind {
    match selector {
        InventorySelector::Named(name)
            if !index.external_inventories.iter().any(|it| it.name == *name) =>
        {
            BrokenLinkKind::UnknownInventory(name.clone())
        }
        // In a role, the prefix is the one of its target.
        InventorySelector::Any => unless_unprefixed(index, entry_types, target, local, |hit, _| {
            how_to_prefix(hit.inventory.name.as_str(), target)
        }),
        InventorySelector::Named(_) | InventorySelector::ExternalOnly => local,
    }
}

/// What to write for a role to find `target` in the inventory or namespace called `name`.
///
/// Its source spells a target with a backslash, or with the brackets of
/// `vector<int>`, in another way than the target itself: with escapes, or behind
/// a title, as the format needs. So for those the message leaves it alone.
pub(crate) fn how_to_prefix(name: &str, target: &str) -> String {
    if target.contains('\\') || (target.contains('<') && target.ends_with('>')) {
        format!("write '{name}:' in front of the target")
    } else {
        format!("write '{name}:{target}'")
    }
}

/// `missed`, what a reference to `target` is that [`resolve_external`] found
/// nothing for, or that an inventory has the target under a type that needs a
/// prefix. `how_to_prefix` says what to write to reach the hit of a
/// type.
pub(crate) fn unless_unprefixed(
    index: &ProjectIndex,
    entry_types: &InventoryEntryTypes,
    target: &str,
    missed: BrokenLinkKind,
    how_to_prefix: impl Fn(&ExternalHit<'_>, &str) -> String,
) -> BrokenLinkKind {
    let mut inventories = index.external_inventories.iter();
    let found =
        inventories.find_map(|inventory| listing_in(inventory, entry_types, target, |_| true));
    match found {
        Some((entry_type, hit)) => BrokenLinkKind::Unprefixed {
            missed: Box::new(missed),
            listing: UnprefixedListing {
                found_in: format!("the inventory '{}'", hit.inventory.name),
                is_in_several: false,
                how_to_prefix: how_to_prefix(&hit, &entry_type),
                how_to_allow: Some(index.unprefixed_types.how_to_allow(&entry_type)),
                entry_type,
            },
        },
        None => missed,
    }
}

/// The inventory entry types a role asking for `object_type` accepts.
///
/// The local aliases first, in the same preference order a local lookup
/// uses, then — for `:attr:` alone — `py:property`, which Sphinx's Python
/// domain lets that role reach but this build has no directive for. A local
/// lookup can never meet one, but the inventory of any project documenting a
/// property with `.. py:property::` lists it. (C needs no such extra: Sphinx
/// files a `.. c:var::` under `c:member`, which the local aliases cover.)
pub(crate) fn external_entry_types(object_type: ObjectType) -> InventoryEntryTypes {
    let mut types: Vec<String> = object_type
        .role_alias_candidates()
        .iter()
        .map(ObjectType::domain_qualified_str)
        .collect();
    if object_type == ObjectType::Py(PyObjectType::Attribute) {
        types.push("py:property".to_string());
    }
    InventoryEntryTypes::Listed(types)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::CObjectType;

    #[test]
    fn test_inventory_entry_types_of_a_label_is_std_label() {
        // Given
        let reference = InlineNode::Reference {
            display: None,
            target: "intro".to_string(),
            link: true,
            span: None,
            inventory: InventorySelector::Any,
        };

        // When / Then
        assert_eq!(
            inventory_entry_types(&reference),
            Some(InventoryEntryTypes::Listed(vec!["std:label".to_string()]))
        );
    }

    #[test]
    fn test_inventory_entry_types_of_any_is_every_type() {
        // Given
        let reference = InlineNode::AnyReference {
            display: None,
            target: "intro".to_string(),
            link: true,
            span: None,
            inventory: InventorySelector::Any,
            format: rinx_ast::SourceFormat::Rst,
        };

        // When / Then
        assert_eq!(
            inventory_entry_types(&reference),
            Some(InventoryEntryTypes::Every)
        );
    }

    #[test]
    fn test_inventory_entry_types_of_an_equation_is_none() {
        // Given
        let reference = InlineNode::EquationReference {
            label: "euler".to_string(),
            link: true,
            span: None,
        };

        // When / Then
        assert_eq!(inventory_entry_types(&reference), None);
    }
    use rinx_inventory::{EntryType, Inventory, InventoryEntry, InventoryName};

    fn inventory(name: &str, entries: &[(&str, &str, &str)]) -> ExternalInventory {
        ExternalInventory::new(
            InventoryName::new(name).unwrap(),
            format!("https://{name}.org/"),
            Inventory {
                project: name.to_string(),
                version: "1.0".to_string(),
                entries: entries
                    .iter()
                    .map(|(entry_name, entry_type, uri)| InventoryEntry {
                        name: (*entry_name).to_string(),
                        entry_type: EntryType::new(entry_type).unwrap(),
                        priority: 1,
                        uri: (*uri).to_string(),
                        display_name: None,
                    })
                    .collect(),
            },
        )
    }

    fn listed(types: &[&str]) -> InventoryEntryTypes {
        InventoryEntryTypes::Listed(types.iter().map(ToString::to_string).collect())
    }

    fn labels() -> InventoryEntryTypes {
        InventoryEntryTypes::only(LABEL_TYPE)
    }

    /// An index with `inventories`, whose entries of the types `unprefixed`
    /// need no prefix.
    fn index(inventories: Vec<ExternalInventory>, unprefixed: &[&str]) -> ProjectIndex {
        ProjectIndex {
            external_inventories: inventories,
            unprefixed_types: crate::test_support::unprefixed_types(unprefixed),
            ..ProjectIndex::default()
        }
    }

    #[test]
    fn test_resolve_external_takes_the_first_declared_inventory_listing_the_target() {
        // Given — two inventories both listing `intro`
        let index = index(
            vec![
                inventory("first", &[("intro", "std:label", "a.html#intro")]),
                inventory("second", &[("intro", "std:label", "b.html#intro")]),
            ],
            &["py", "std"],
        );

        // When
        let hit = resolve_external(&index, &labels(), "intro", &InventorySelector::Any).unwrap();

        // Then
        assert_eq!(hit.inventory.name.as_str(), "first");
    }

    #[test]
    fn test_resolve_external_honours_an_inventory_prefix() {
        // Given
        let index = index(
            vec![
                inventory("first", &[("intro", "std:label", "a.html#intro")]),
                inventory("second", &[("intro", "std:label", "b.html#intro")]),
            ],
            &["py", "std"],
        );

        // When
        let hit =
            resolve_external(&index, &labels(), "second:intro", &InventorySelector::Any).unwrap();

        // Then
        assert_eq!(hit.inventory.name.as_str(), "second");
        assert_eq!(hit.href("index.rst"), "https://second.org/b.html#intro");
    }

    #[test]
    fn test_resolve_external_tries_a_colon_target_as_written_first() {
        // Given — a label that itself contains a colon
        let index = index(
            vec![inventory(
                "first",
                &[("first:intro", "std:label", "a.html#first-intro")],
            )],
            &["py", "std"],
        );

        // When
        let hit =
            resolve_external(&index, &labels(), "first:intro", &InventorySelector::Any).unwrap();

        // Then
        assert_eq!(hit.target.uri, "a.html#first-intro");
    }

    #[test]
    fn test_resolve_external_ignores_a_prefix_naming_no_inventory() {
        // Given
        let index = index(
            vec![inventory("first", &[("intro", "std:label", "a.html")])],
            &["py", "std"],
        );

        // When / Then
        assert!(
            resolve_external(&index, &labels(), "nope:intro", &InventorySelector::Any).is_none()
        );
    }

    #[test]
    fn test_resolve_external_tries_entry_types_in_order() {
        // Given — an exception, asked for by a class role
        let index = index(
            vec![inventory(
                "python",
                &[("ValueError", "py:exception", "exceptions.html#ValueError")],
            )],
            &["py", "std"],
        );
        let types = external_entry_types(ObjectType::Py(PyObjectType::Class));

        // When
        let hit = resolve_external(&index, &types, "ValueError", &InventorySelector::Any);

        // Then
        assert!(hit.is_some());
    }

    #[test]
    fn test_resolve_external_finds_nothing_in_no_inventories() {
        // Given / When / Then
        assert!(
            resolve_external(
                &ProjectIndex::default(),
                &labels(),
                "intro",
                &InventorySelector::Any
            )
            .is_none()
        );
    }

    #[test]
    fn test_resolve_external_searches_only_a_named_inventory() {
        // Given — both list `intro`, and the role names the second
        let index = index(
            vec![
                inventory("first", &[("intro", "std:label", "a.html#intro")]),
                inventory("second", &[("intro", "std:label", "b.html#intro")]),
            ],
            &["py", "std"],
        );
        let selector = InventorySelector::Named(InventoryName::new("second").unwrap());

        // When
        let hit = resolve_external(&index, &labels(), "intro", &selector).unwrap();

        // Then
        assert_eq!(hit.inventory.name.as_str(), "second");
    }

    #[test]
    fn test_resolve_external_does_not_fall_back_from_a_named_inventory() {
        // Given — only the first lists `intro`, and the role names the second
        let index = index(
            vec![
                inventory("first", &[("intro", "std:label", "a.html#intro")]),
                inventory("second", &[]),
            ],
            &["py", "std"],
        );
        let selector = InventorySelector::Named(InventoryName::new("second").unwrap());

        // When / Then
        assert!(resolve_external(&index, &labels(), "intro", &selector).is_none());
    }

    #[test]
    fn test_unresolved_kind_reports_an_undeclared_inventory() {
        // Given
        let index = index(vec![inventory("python", &[])], &["py", "std"]);
        let selector = InventorySelector::Named(InventoryName::new("numpy").unwrap());

        // When
        let kind = unresolved_kind(
            &index,
            &labels(),
            "intro",
            &selector,
            BrokenLinkKind::Reference,
        );

        // Then
        assert_eq!(
            kind,
            BrokenLinkKind::UnknownInventory(InventoryName::new("numpy").unwrap())
        );
    }

    #[test]
    fn test_unresolved_kind_keeps_the_local_kind_otherwise() {
        // Given
        let index = index(vec![inventory("python", &[])], &["py", "std"]);
        let declared = InventorySelector::Named(InventoryName::new("python").unwrap());

        // When / Then
        assert_eq!(
            unresolved_kind(
                &index,
                &labels(),
                "intro",
                &declared,
                BrokenLinkKind::Reference
            ),
            BrokenLinkKind::Reference
        );
        assert_eq!(
            unresolved_kind(
                &index,
                &labels(),
                "intro",
                &InventorySelector::ExternalOnly,
                BrokenLinkKind::TermReference
            ),
            BrokenLinkKind::TermReference
        );
    }

    #[test]
    fn test_external_entry_types_adds_property_for_an_attribute_role() {
        // Given / When
        let types = external_entry_types(ObjectType::Py(PyObjectType::Attribute));

        // Then
        assert_eq!(types, listed(&["py:attribute", "py:property"]));
    }

    #[test]
    fn test_external_entry_types_adds_nothing_for_a_c_member_role() {
        // Given / When
        let types = external_entry_types(ObjectType::C(CObjectType::Member));

        // Then
        assert_eq!(types, listed(&["c:member", "c:macro"]));
    }

    #[test]
    fn test_external_entry_types_keeps_the_local_alias_order() {
        // Given / When
        let types = external_entry_types(ObjectType::Py(PyObjectType::Exception));

        // Then
        assert_eq!(types, listed(&["py:exception", "py:class"]));
    }

    #[test]
    fn test_tooltip_names_project_and_version() {
        // Given
        let index = index(
            vec![inventory("python", &[("intro", "std:label", "a.html")])],
            &["py", "std"],
        );
        let hit = resolve_external(&index, &labels(), "intro", &InventorySelector::Any).unwrap();

        // When / Then
        assert_eq!(hit.tooltip(), "(in python v1.0)");
    }

    #[test]
    fn test_resolve_external_any_finds_a_target_under_any_entry_type() {
        // Given — `dict` listed only as a class, `intro` only as a label
        let index = index(
            vec![inventory(
                "python",
                &[
                    ("dict", "py:class", "stdtypes.html#dict"),
                    ("intro", "std:label", "intro.html#intro"),
                ],
            )],
            &["py", "std"],
        );

        // When
        let class = resolve_external(
            &index,
            &InventoryEntryTypes::Every,
            "dict",
            &InventorySelector::Any,
        );
        let label = resolve_external(
            &index,
            &InventoryEntryTypes::Every,
            "intro",
            &InventorySelector::Any,
        );

        // Then
        assert_eq!(class.unwrap().target.uri, "stdtypes.html#dict");
        assert_eq!(label.unwrap().target.uri, "intro.html#intro");
    }

    #[test]
    fn test_resolve_external_any_honours_a_named_selector_and_a_prefix() {
        // Given
        let index = index(
            vec![
                inventory("first", &[("intro", "std:label", "a.html#intro")]),
                inventory("second", &[("intro", "std:label", "b.html#intro")]),
            ],
            &["py", "std"],
        );
        let second = InventorySelector::Named(InventoryName::new("second").unwrap());

        // When
        let named = resolve_external(&index, &InventoryEntryTypes::Every, "intro", &second);
        let prefixed = resolve_external(
            &index,
            &InventoryEntryTypes::Every,
            "second:intro",
            &InventorySelector::Any,
        );

        // Then
        assert_eq!(named.unwrap().inventory.name.as_str(), "second");
        assert_eq!(prefixed.unwrap().inventory.name.as_str(), "second");
    }

    #[test]
    fn test_resolve_external_any_finds_nothing_for_an_unlisted_target() {
        // Given
        let index = index(
            vec![inventory("python", &[("dict", "py:class", "x.html")])],
            &["py", "std"],
        );

        // When
        let hit = resolve_external(
            &index,
            &InventoryEntryTypes::Every,
            "list",
            &InventorySelector::Any,
        );

        // Then
        assert!(hit.is_none());
    }

    /// A site linking into `python`, which has a class, an exception and a
    /// label, without a prefix for the types `unprefixed`.
    fn python(unprefixed: &[&str]) -> ProjectIndex {
        let entries = [
            ("dict", "py:class", "dict.html"),
            ("ValueError", "py:exception", "errors.html"),
            ("intro", "std:label", "intro.html"),
        ];
        index(vec![inventory("python", &entries)], unprefixed)
    }

    fn hit(index: &ProjectIndex, types: &InventoryEntryTypes, target: &str) -> Option<String> {
        resolve_external(index, types, target, &InventorySelector::Any)
            .map(|hit| hit.target.uri.clone())
    }

    #[test]
    fn test_a_type_that_is_not_listed_needs_a_prefix() {
        // Given
        let index = python(&[]);
        let selectors = [
            InventorySelector::ExternalOnly,
            InventorySelector::Named(InventoryName::new("python").unwrap()),
        ];

        // When / Then
        assert_eq!(hit(&index, &labels(), "intro"), None);
        assert_eq!(hit(&index, &InventoryEntryTypes::Every, "dict"), None);
        let found = hit(&index, &labels(), "python:intro");
        assert_eq!(found.as_deref(), Some("intro.html"));
        let found = hit(&index, &InventoryEntryTypes::Every, "python:dict");
        assert_eq!(found.as_deref(), Some("dict.html"));
        for selector in selectors {
            assert!(resolve_external(&index, &labels(), "intro", &selector).is_some());
        }
    }

    #[test]
    fn test_the_type_of_what_is_found_decides_not_the_role() {
        // Given — `:py:class:` accepts an exception as well
        let class = external_entry_types(ObjectType::Py(PyObjectType::Class));
        let index = python(&["py:class"]);

        // When / Then
        assert!(hit(&index, &class, "dict").is_some());
        assert_eq!(hit(&index, &class, "ValueError"), None);
        assert!(hit(&python(&["py:exception"]), &class, "ValueError").is_some());
    }

    #[test]
    fn test_a_listed_type_is_found_behind_one_that_is_not() {
        // Given — one name in two types, of which the second is listed, and
        // an inventory before that has only the first
        let first = inventory("first", &[("open", "c:function", "1.html")]);
        let both = [
            ("open", "c:function", "2.html"),
            ("open", "py:function", "3.html"),
        ];
        let index = index(vec![first, inventory("second", &both)], &["py"]);

        // When
        let found = hit(&index, &InventoryEntryTypes::Every, "open");

        // Then
        assert_eq!(found.as_deref(), Some("3.html"));
    }

    #[test]
    fn test_a_target_with_a_colon_is_looked_up_as_written_among_the_listed_types_alone() {
        // Given
        let entries = [
            ("python:intro", "std:label", "colon.html"),
            ("intro", "std:label", "intro.html"),
        ];
        let inventories = || vec![inventory("python", &entries)];

        // When
        let listed = hit(&index(inventories(), &["std"]), &labels(), "python:intro");
        let unlisted = hit(&index(inventories(), &[]), &labels(), "python:intro");

        // Then
        assert_eq!(listed.as_deref(), Some("colon.html"));
        assert_eq!(unlisted.as_deref(), Some("intro.html"));
    }

    fn reported(
        index: &ProjectIndex,
        target: &str,
        selector: &InventorySelector,
    ) -> BrokenLinkKind {
        let missed = BrokenLinkKind::Reference;
        unresolved_kind(index, &labels(), target, selector, missed)
    }

    #[test]
    fn test_unresolved_kind_names_the_prefix_and_the_type() {
        // Given
        let any = InventorySelector::Any;

        // When
        let kind = reported(&python(&["py"]), "intro", &any);

        // Then
        assert_eq!(
            kind,
            BrokenLinkKind::Unprefixed {
                missed: Box::new(BrokenLinkKind::Reference),
                listing: UnprefixedListing {
                    found_in: "the inventory 'python'".to_string(),
                    is_in_several: false,
                    entry_type: "std:label".to_string(),
                    how_to_prefix: "write 'python:intro'".to_string(),
                    how_to_allow: Some(
                        "add 'std:label' to unprefixed_types in rinx.toml".to_string()
                    ),
                },
            }
        );
        assert!(hit(&python(&[]), &labels(), "python:intro").is_some());
    }

    #[test]
    fn test_unresolved_kind_says_nothing_of_a_prefix_that_would_not_help() {
        // Given
        let index = python(&[]);

        // When / Then — a class is no label, and `:external:` needs no prefix
        for (target, selector) in [
            ("dict", InventorySelector::Any),
            ("nope", InventorySelector::Any),
            ("nope", InventorySelector::ExternalOnly),
        ] {
            assert_eq!(
                reported(&index, target, &selector),
                BrokenLinkKind::Reference
            );
        }
    }
}
