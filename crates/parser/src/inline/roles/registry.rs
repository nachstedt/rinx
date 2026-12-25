//! The registry roles — `:pep:`, `:rfc:`, `:cve:` and `:cwe:` — which link a
//! numbered document outside the site and index the place it was mentioned.
//!
//! Flat under `roles/` for the reason `download.rs` is: they name something
//! outside every domain — here a page outside the site altogether. The one
//! part of such a role that can be wrong on its own is the target, so that
//! is what this handler checks, by its registry's rules; the anchor its index
//! entry links to is minted once the whole document is parsed, and the URL
//! only while rendering.

use rinx_ast::{InlineNode, Registry, RegistryTarget, RoleRefusal};

use crate::explicit_title::split_optional_title;
use crate::inline::escapes::{MarkedText, unescape};
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:pep:`, `:rfc:`, `:cve:` and `:cwe:`, the registry roles: one spec,
/// since they are one construct whose name names the registry. No
/// `:external:` prefix and no domain: they link outside the site by
/// construction, through a registry's own address rather than an inventory.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["pep", "rfc", "cve", "cwe"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Link a PEP, an RFC, a CVE or a CWE by its number, and index it.",
};

/// Builds the `InlineNode` for the role of `registry`, written as `source`.
///
/// The target is unescaped before it is read, since Sphinx hands `int()` the
/// text docutils already unescaped. A target its registry cannot link
/// becomes an [`InlineNode::RefusedRole`] showing the role's source, which
/// the whole-document pass reports at this role's span. There is no `!`
/// form: Sphinx's roles have none, and `!8` is not a number.
pub(crate) fn handle_registry_role(
    registry: Registry,
    text: &MarkedText<'_>,
    source: &MarkedText<'_>,
) -> InlineNode {
    let (display, target) = split_optional_title(text.marked());
    let target = unescape(&target);
    match RegistryTarget::parse(registry, &target) {
        Ok(target) => InlineNode::RegistryReference {
            target,
            display,
            index_id: String::new(),
            span: None,
        },
        Err(_) => InlineNode::RefusedRole {
            text: source.marked().to_string(),
            refusal: RoleRefusal::RegistryTarget { registry, target },
            span: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    #[test]
    fn test_spec_names_every_registry() {
        // When / Then
        let names: Vec<&str> = Registry::ALL.into_iter().map(Registry::role_name).collect();
        assert_eq!(SPEC.names, names);
    }

    fn reference(registry: Registry, target: &str, display: Option<&str>) -> InlineNode {
        InlineNode::RegistryReference {
            target: RegistryTarget::parse(registry, target).unwrap(),
            display: display.map(str::to_string),
            index_id: String::new(),
            span: None,
        }
    }

    fn refused(text: &str, registry: Registry, target: &str) -> InlineNode {
        InlineNode::RefusedRole {
            text: text.to_string(),
            refusal: RoleRefusal::RegistryTarget {
                registry,
                target: target.to_string(),
            },
            span: None,
        }
    }

    #[test]
    fn test_handle_registry_role_reads_a_bare_number() {
        // Given / When
        let node = role_node(":pep:`8`", Domain::Py);

        // Then
        assert_eq!(node, reference(Registry::Pep, "8", None));
    }

    #[test]
    fn test_handle_registry_role_keeps_a_fragment_in_the_target() {
        // Given / When
        let node = role_node(":rfc:`2324#section-2.3`", Domain::Py);

        // Then
        assert_eq!(node, reference(Registry::Rfc, "2324#section-2.3", None));
    }

    #[test]
    fn test_handle_registry_role_splits_an_explicit_title() {
        // Given / When
        let node = role_node(":cwe:`Out-of-bounds Write <787>`", Domain::Py);

        // Then
        assert_eq!(
            node,
            reference(Registry::Cwe, "787", Some("Out-of-bounds Write"))
        );
    }

    #[test]
    fn test_handle_registry_role_reads_a_cve_identifier() {
        // Given / When
        let node = role_node(":cve:`2024-3094`", Domain::Py);

        // Then
        assert_eq!(node, reference(Registry::Cve, "2024-3094", None));
    }

    #[test]
    fn test_handle_registry_role_refuses_by_the_registry_rules() {
        // Given / When / Then — the target kept for the diagnostic
        assert_eq!(
            role_node(":pep:`Style <abc>`", Domain::Py),
            refused(":pep:`Style <abc>`", Registry::Pep, "abc")
        );
        assert_eq!(
            role_node(":cve:`CVE-2024-3094`", Domain::Py),
            refused(":cve:`CVE-2024-3094`", Registry::Cve, "CVE-2024-3094")
        );
        assert_eq!(
            role_node(":rfc:`HTTP`", Domain::Py),
            refused(":rfc:`HTTP`", Registry::Rfc, "HTTP")
        );
    }

    #[test]
    fn test_handle_registry_role_has_no_bang_form() {
        // Given / When
        let node = role_node(":pep:`!8`", Domain::Py);

        // Then
        assert!(matches!(node, InlineNode::RefusedRole { .. }), "{node:?}");
    }
}
