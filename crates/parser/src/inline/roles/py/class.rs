use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["class"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a Python class.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::domain_role_node;
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_class_role_resolves_class_role() {
        let result = domain_role_node(":class:`Greeter`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Class),
                name: "Greeter".to_string(),
                display: "Greeter".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_class_role_answers_none_when_domain_lacks_class_role() {
        let result = domain_role_node(":class:`Greeter`", Domain::C);
        assert_eq!(result, None);
    }
}
