use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["exc"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a Python exception.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_exc_role_resolves_exc_role() {
        let result = domain_role_node(":exc:`GreeterError`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
                name: "GreeterError".to_string(),
                display: "GreeterError".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_exc_role_answers_none_when_domain_lacks_exc_role() {
        let result = domain_role_node(":exc:`GreeterError`", Domain::C);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_exc_role_bang_prefix_suppresses_link() {
        let result = domain_role_node(":exc:`!GreeterError`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
                name: "GreeterError".to_string(),
                display: "GreeterError".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_exc_role_tilde_prefix_shortens_display() {
        let result = domain_role_node(":exc:`~greetings.GreeterError`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
                name: "greetings.GreeterError".to_string(),
                display: "GreeterError".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_exc_variant_bare_uses_default_domain() {
        let result = role_node(":exc:`GreeterError`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
                name: "GreeterError".to_string(),
                display: "GreeterError".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_exc_variant_explicit_py_domain() {
        let result = role_node(":py:exc:`GreeterError`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
                name: "GreeterError".to_string(),
                display: "GreeterError".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_exc_variant_is_refused_when_unresolvable() {
        let result = role_node(":exc:`GreeterError`", Domain::C);
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":exc:`GreeterError`"),
            "{result:?}"
        );
    }
}
