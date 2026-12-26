use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["meth"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a method of a Python class.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::domain_role_node;
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_meth_role_resolves_meth_role() {
        let result = domain_role_node(":meth:`greet`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Method),
                name: "greet".to_string(),
                display: "greet()".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_meth_role_answers_none_when_domain_lacks_meth_role() {
        let result = domain_role_node(":meth:`greet`", Domain::C);
        assert_eq!(result, None);
    }
}
