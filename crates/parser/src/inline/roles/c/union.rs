use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["union"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C union.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_union_role_resolves_via_explicit_c_domain() {
        let result = domain_role_node(":c:union:`Number`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Union),
                name: "Number".to_string(),
                display: "Number".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_union_role_resolves_bare_role_via_default_domain() {
        let result = domain_role_node(":union:`Number`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Union),
                name: "Number".to_string(),
                display: "Number".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_union_role_answers_none_when_domain_lacks_union_role() {
        let result = domain_role_node(":union:`Number`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_union_variant() {
        let result = role_node(":c:union:`Number`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Union),
                name: "Number".to_string(),
                display: "Number".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
