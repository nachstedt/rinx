use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["type"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C type.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_type_role_resolves_via_explicit_c_domain() {
        let result = domain_role_node(":c:type:`PyMemAllocatorDomain`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Type),
                name: "PyMemAllocatorDomain".to_string(),
                display: "PyMemAllocatorDomain".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_type_role_resolves_bare_role_via_default_domain() {
        let result = domain_role_node(":type:`PyMemAllocatorDomain`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Type),
                name: "PyMemAllocatorDomain".to_string(),
                display: "PyMemAllocatorDomain".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_type_role_answers_none_when_domain_lacks_type_role() {
        let result = domain_role_node(":type:`PyMemAllocatorDomain`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_type_variant() {
        let result = role_node(":c:type:`PyMemAllocatorDomain`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Type),
                name: "PyMemAllocatorDomain".to_string(),
                display: "PyMemAllocatorDomain".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_type_role_strips_call_parens() {
        // Given / When — the rule lives in the shared target parser, so it is
        // not confined to the call-shaped roles.
        let result = domain_role_node(":c:type:`Py_tracefunc()`", Domain::C).unwrap();

        // Then
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Type),
                name: "Py_tracefunc".to_string(),
                display: "Py_tracefunc()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
