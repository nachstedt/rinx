use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["func"],
    domains: &[Domain::Py, Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a function.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_func_role_resolves_via_given_domain() {
        let result = domain_role_node(":func:`foo`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                name: "foo".to_string(),
                display: "foo()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_bare_uses_default_domain() {
        let result = role_node(":func:`foo`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                name: "foo".to_string(),
                display: "foo()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_explicit_py_domain() {
        let result = role_node(":py:func:`foo`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                name: "foo".to_string(),
                display: "foo()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_explicit_c_domain() {
        let result = role_node(":c:func:`add`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                name: "add".to_string(),
                display: "add()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_bang_prefix_suppresses_link() {
        let result = role_node(":func:`!foo`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                name: "foo".to_string(),
                display: "foo()".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_tilde_prefix_shortens_display() {
        let result = role_node(":func:`~pkg.mod.foo`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                name: "pkg.mod.foo".to_string(),
                display: "foo()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_explicit_title() {
        // Given / When — the confirmed docs/dev/known_bugs.md example, with the role
        // markup escaped as `parse_inline_text` would hand it over.
        let result = role_node(r":func:`spawn\* <spawnl>`", Domain::Py);

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                name: "spawnl".to_string(),
                display: "spawn*".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_func_role_strips_call_parens_from_a_c_domain_target() {
        // Given / When — `Doc/c-api/object.rst`'s own spelling.
        let result = domain_role_node(":c:func:`Py_TYPE()`", Domain::C).unwrap();

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                name: "Py_TYPE".to_string(),
                display: "Py_TYPE()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_func_role_strips_call_parens_from_a_py_domain_target() {
        // Given / When — `Doc/library/compileall.rst`'s own spelling.
        let result = domain_role_node(":py:func:`sys.getrecursionlimit()`", Domain::Py).unwrap();

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                name: "sys.getrecursionlimit".to_string(),
                display: "sys.getrecursionlimit()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_func_variant_strips_call_parens() {
        // Given / When — routed through the dispatcher with an unrelated
        // default domain, so the explicit `c:` prefix is what picks the rule.
        let result = role_node(":c:func:`Py_SIZE()`", Domain::Py);

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                name: "Py_SIZE".to_string(),
                display: "Py_SIZE()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
