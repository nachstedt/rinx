use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["struct"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C struct.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_struct_role_resolves_via_explicit_c_domain() {
        let result = domain_role_node(":c:struct:`Data`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Struct),
                name: "Data".to_string(),
                display: "Data".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_struct_role_resolves_bare_role_via_default_domain() {
        let result = domain_role_node(":struct:`Data`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Struct),
                name: "Data".to_string(),
                display: "Data".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_struct_role_answers_none_when_domain_lacks_struct_role() {
        let result = domain_role_node(":struct:`Data`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_struct_variant() {
        let result = role_node(":c:struct:`Data`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Struct),
                name: "Data".to_string(),
                display: "Data".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
