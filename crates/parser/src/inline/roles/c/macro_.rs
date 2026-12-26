use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["macro"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C macro.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_macro_role_resolves_via_explicit_c_domain() {
        let result = domain_role_node(":c:macro:`MAX`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "MAX".to_string(),
                display: "MAX".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_macro_role_resolves_bare_role_via_default_domain() {
        let result = domain_role_node(":macro:`MAX`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "MAX".to_string(),
                display: "MAX".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_macro_role_answers_none_when_domain_lacks_macro_role() {
        let result = domain_role_node(":macro:`MAX`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_macro_role_bang_prefix_suppresses_link() {
        let result = domain_role_node(":macro:`!MAX`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "MAX".to_string(),
                display: "MAX".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_macro_role_tilde_prefix_shortens_display() {
        let result = domain_role_node(":macro:`~pkg.MAX`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "pkg.MAX".to_string(),
                display: "MAX".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_macro_variant_bare_uses_default_domain() {
        let result = role_node(":macro:`MAX`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "MAX".to_string(),
                display: "MAX".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_macro_variant_is_refused_when_unresolvable() {
        let result = role_node(":macro:`MAX`", Domain::Py);
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":macro:`MAX`"),
            "{result:?}"
        );
    }
    #[test]
    fn test_handle_macro_role_strips_call_parens() {
        // Given / When — `Doc/whatsnew/2.6.rst` references function-like
        // macros as :c:macro:`PyModule_AddIntMacro()`.
        let result = domain_role_node(":c:macro:`MAX()`", Domain::C).unwrap();

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                name: "MAX".to_string(),
                display: "MAX()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
