use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["mod"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a Python module.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_mod_role_resolves_when_domain_defines_mod_role() {
        let result = domain_role_node(":mod:`greetings`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
                name: "greetings".to_string(),
                display: "greetings".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_mod_role_answers_none_when_domain_lacks_mod_role() {
        let result = domain_role_node(":mod:`greetings`", Domain::C);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_mod_variant_bare_uses_default_domain() {
        let result = role_node(":mod:`greetings`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
                name: "greetings".to_string(),
                display: "greetings".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_mod_variant_explicit_py_domain() {
        let result = role_node(":py:mod:`greetings`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
                name: "greetings".to_string(),
                display: "greetings".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_mod_variant_bang_prefix_suppresses_link() {
        let result = role_node(":mod:`!curses`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
                name: "curses".to_string(),
                display: "curses".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_mod_variant_tilde_prefix_shortens_display() {
        let result = role_node(":mod:`~pkg.submodule`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
                name: "pkg.submodule".to_string(),
                display: "submodule".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_mod_variant_is_refused_when_unresolvable() {
        // Given — the `mod` role is Python-only, so a bare `:mod:` role in a
        // library whose default domain is `c` doesn't resolve to any object type.
        let result = role_node(":mod:`greetings`", Domain::C);
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":mod:`greetings`"),
            "{result:?}"
        );
    }
}
