//! Reading a role's name as a document writes it: `external+python:py:func`
//! is the role `func` of the domain `py`, looked up in one inventory.
//!
//! The name alone, without the syntax around it, so every way of writing a
//! role reads it here.

use rinx_ast::{Domain, InventoryName, InventorySelector};

/// A role's written name, split into its parts.
///
/// Any text splits; whether the parts name a role is
/// [`super::role_table`]'s to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RoleName<'n> {
    /// What an `external:` or `external+name:` prefix asks for:
    /// [`InventorySelector::Any`] without one.
    pub(super) inventory: InventorySelector,
    domain: Option<&'n str>,
    name: &'n str,
}

impl<'n> RoleName<'n> {
    pub(super) fn read(written: &'n str) -> Self {
        let (inventory, qualified) = match split_external_prefix(written) {
            None => (InventorySelector::Any, written),
            Some((None, rest)) => (InventorySelector::ExternalOnly, rest),
            Some((Some(inventory), rest)) => (InventorySelector::Named(inventory), rest),
        };
        let (domain, name) = match qualified.split_once(':') {
            None => (None, qualified),
            Some((domain, name)) => (Some(domain), name),
        };
        Self {
            inventory,
            domain,
            name,
        }
    }

    /// The one of `names` the role is called, its domain aside. In any letter
    /// case, as docutils and Sphinx lower both.
    pub(super) fn find_in(&self, names: &[&'static str]) -> Option<&'static str> {
        names
            .iter()
            .copied()
            .find(|name| name.eq_ignore_ascii_case(self.name))
    }

    /// Whether the name is qualified with a domain, known or not.
    pub(super) const fn is_qualified(&self) -> bool {
        self.domain.is_some()
    }

    /// The one of `domains` the name is qualified with, in any letter case.
    pub(super) fn domain_in(&self, domains: &[Domain]) -> Option<Domain> {
        let written = self.domain?;
        domains
            .iter()
            .copied()
            .find(|domain| domain.as_str().eq_ignore_ascii_case(written))
    }
}

/// Splits Sphinx's `external:` or `external+name:` prefix off a role's
/// `written` name: the inventory it names, if it names one, and the rest.
/// `None` when it has no such prefix.
///
/// In lower case only, as Sphinx reads the prefix before it lowers the name.
pub(super) fn split_external_prefix(written: &str) -> Option<(Option<InventoryName>, &str)> {
    let after = written.strip_prefix("external")?;
    if let Some(rest) = after.strip_prefix(':') {
        return Some((None, rest));
    }
    let (inventory, rest) = after.strip_prefix('+')?.split_once(':')?;
    Some((Some(InventoryName::new(inventory).ok()?), rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_splits_every_part() {
        // Given
        let numpy = InventorySelector::Named(InventoryName::new("numpy").unwrap());
        for (written, inventory, domain, name) in [
            ("ref", InventorySelector::Any, None, "ref"),
            ("py:func", InventorySelector::Any, Some("py"), "func"),
            ("a:b:c", InventorySelector::Any, Some("a"), "b:c"),
            ("external:ref", InventorySelector::ExternalOnly, None, "ref"),
            ("external+numpy:py:class", numpy, Some("py"), "class"),
            ("", InventorySelector::Any, None, ""),
        ] {
            // When / Then
            assert_eq!(
                RoleName::read(written),
                RoleName {
                    inventory,
                    domain,
                    name
                },
                "{written}"
            );
        }
    }

    #[test]
    fn test_find_in_ignores_letter_case_but_not_the_rest_of_the_name() {
        // Given
        let names = ["sub", "sup"];

        // When / Then
        assert_eq!(RoleName::read("Sup").find_in(&names), Some("sup"));
        assert_eq!(RoleName::read("py:sub").find_in(&names), Some("sub"));
        assert_eq!(RoleName::read("subs").find_in(&names), None);
    }

    #[test]
    fn test_is_qualified_by_any_domain() {
        // Given / When / Then
        assert!(RoleName::read("cpp:class").is_qualified());
        assert!(!RoleName::read("external:class").is_qualified());
    }

    #[test]
    fn test_domain_in_finds_only_a_listed_domain() {
        // Given
        let domains = [Domain::Py];

        // When / Then
        assert_eq!(
            RoleName::read("PY:func").domain_in(&domains),
            Some(Domain::Py)
        );
        assert_eq!(RoleName::read("c:func").domain_in(&domains), None);
        assert_eq!(RoleName::read("func").domain_in(&domains), None);
    }

    #[test]
    fn test_split_external_prefix_reads_the_inventory_it_names() {
        // Given / When / Then
        assert_eq!(split_external_prefix("external:ref"), Some((None, "ref")));
        assert_eq!(
            split_external_prefix("external+a.b*:py:func"),
            Some((Some(InventoryName::new("a.b*").unwrap()), "py:func"))
        );
    }

    #[test]
    fn test_split_external_prefix_refuses_what_is_none() {
        // Given / When / Then
        for written in [
            "ref",
            "external",
            "External:ref",
            "externals:ref",
            "external+:ref",
            "external+a",
            "external+a b:ref",
            "external+a+b:ref",
        ] {
            assert_eq!(split_external_prefix(written), None, "{written}");
        }
    }
}
