use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["attr"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference an attribute of a Python class.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_attr_role_resolves_when_domain_defines_attr_role() {
        let result = domain_role_node(":attr:`Greeter.name`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Attribute),
                name: "Greeter.name".to_string(),
                display: "Greeter.name".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_attr_role_explicit_title_splits_display_from_target() {
        let result = domain_role_node(":attr:`the name <Greeter.name>`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Attribute),
                name: "Greeter.name".to_string(),
                display: "the name".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_attr_role_answers_none_when_domain_lacks_attr_role() {
        let result = domain_role_node(":attr:`Greeter.name`", Domain::C);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_attr_variant() {
        let result = role_node(":attr:`Greeter.name`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Attribute),
                name: "Greeter.name".to_string(),
                display: "Greeter.name".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_attr_variant_bang_prefix_suppresses_link() {
        let result = role_node(":attr:`!Greeter.secret`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Attribute),
                name: "Greeter.secret".to_string(),
                display: "Greeter.secret".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_attr_variant_tilde_prefix_shortens_display() {
        let result = role_node(":attr:`~Greeter.name`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Attribute),
                name: "Greeter.name".to_string(),
                display: "name".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
