use rinx_ast::Domain;

use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `py`'s `:data:`, also spelled `:const:`: Sphinx has no `py:const`
/// directive, so both name a [`rinx_ast::PyObjectType::Data`].
pub(crate) const PY_SPEC: RoleSpec = RoleSpec {
    names: &["data", "const"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a module-level variable or constant.",
};

/// `c`'s `:member:`, also spelled `:data:` and `:var:`, which Sphinx's C
/// domain documents as equivalent: all name a [`rinx_ast::CObjectType::Member`],
/// so `:c:data:` and `:c:var:` link to the same definition.
pub(crate) const C_SPEC: RoleSpec = RoleSpec {
    names: &["member", "data", "var"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C struct member or variable.",
};

#[cfg(test)]
mod tests {
    use crate::inline::test_support::{domain_role_node, role_node};
    use rinx_ast::{Domain, InlineNode, ObjectType, TargetSearchOrder};

    #[test]
    fn test_handle_data_role_resolves_data_role() {
        let result = domain_role_node(":data:`DEFAULT_TIMEOUT`", Domain::Py).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
                name: "DEFAULT_TIMEOUT".to_string(),
                display: "DEFAULT_TIMEOUT".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_data_role_resolves_const_role_to_same_object_type_as_data() {
        // Given — real Sphinx has no separate `py:const` directive; `:const:`
        // is just an alternate role spelling for a `py:data` object.
        let data_result = domain_role_node(":data:`DEFAULT_TIMEOUT`", Domain::Py).unwrap();
        let const_result = domain_role_node(":const:`DEFAULT_TIMEOUT`", Domain::Py).unwrap();

        // Then
        assert_eq!(data_result, const_result);
    }
    #[test]
    fn test_handle_data_role_resolves_data_role_for_c_domain() {
        let result = domain_role_node(":data:`Py_mod_exec`", Domain::C).unwrap();
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Member),
                name: "Py_mod_exec".to_string(),
                display: "Py_mod_exec".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_data_role_resolves_var_role_to_same_object_type_as_data_for_c_domain() {
        // Given — real Sphinx documents `:c:member:`/`:c:data:`/`:c:var:` as
        // equivalent role spellings for the same object.
        let data_result = domain_role_node(":data:`errno`", Domain::C).unwrap();
        let var_result = domain_role_node(":var:`errno`", Domain::C).unwrap();

        // Then
        assert_eq!(data_result, var_result);
    }
    #[test]
    fn test_handle_data_role_resolves_member_role_to_same_object_type_as_data_for_c_domain() {
        // Given — `:c:member:` is the canonical spelling; `:c:data:`/`:c:var:`
        // are equivalent alternates.
        let data_result = domain_role_node(":data:`count`", Domain::C).unwrap();
        let member_result = domain_role_node(":member:`count`", Domain::C).unwrap();

        // Then
        assert_eq!(data_result, member_result);
    }
    #[test]
    fn test_handle_data_role_answers_none_when_domain_lacks_member_role() {
        // Given — `member` is C-only, so it doesn't resolve for `py`.
        let result = domain_role_node(":member:`count`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_data_role_answers_none_when_domain_lacks_const_role() {
        // Given — `const` is Python-only, so it doesn't resolve for `c`.
        let result = domain_role_node(":const:`DEFAULT_TIMEOUT`", Domain::C);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_data_role_answers_none_when_domain_lacks_var_role() {
        // Given — `var` is C-only, so it doesn't resolve for `py`.
        let result = domain_role_node(":var:`errno`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_role_data_variant_bare_uses_default_domain() {
        let result = role_node(":data:`DEFAULT_TIMEOUT`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
                name: "DEFAULT_TIMEOUT".to_string(),
                display: "DEFAULT_TIMEOUT".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_const_spelling_explicit_py_domain() {
        let result = role_node(":py:const:`DEFAULT_TIMEOUT`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
                name: "DEFAULT_TIMEOUT".to_string(),
                display: "DEFAULT_TIMEOUT".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_bang_prefix_suppresses_link() {
        let result = role_node(":data:`!SECRET_KEY`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
                name: "SECRET_KEY".to_string(),
                display: "SECRET_KEY".to_string(),
                link: false,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_tilde_prefix_shortens_display() {
        let result = role_node(":data:`~pkg.CONST`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
                name: "pkg.CONST".to_string(),
                display: "CONST".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_is_refused_when_unresolvable() {
        // Given — `data`/`const` roles are Python-only, so a bare `:const:`
        // role in a library whose default domain is `c` doesn't resolve.
        let result = role_node(":const:`DEFAULT_TIMEOUT`", Domain::C);
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":const:`DEFAULT_TIMEOUT`"),
            "{result:?}"
        );
    }
    #[test]
    fn test_handle_role_data_variant_explicit_c_domain() {
        // Given — the confirmed docs/dev/known_bugs.md regression: `:c:data:` must
        // resolve with `domain = Some("c")`, not fall through to a truncated
        // bare `:data:` match with `domain = None`.
        let result = role_node(":c:data:`Py_mod_exec`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Member),
                name: "Py_mod_exec".to_string(),
                display: "Py_mod_exec".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_var_spelling_explicit_c_domain() {
        let result = role_node(":c:var:`errno`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Member),
                name: "errno".to_string(),
                display: "errno".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_bare_role_uses_default_c_domain() {
        let result = role_node(":data:`Py_tp_bases`", Domain::C);
        assert_eq!(
            result,
            InlineNode::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Member),
                name: "Py_tp_bases".to_string(),
                display: "Py_tp_bases".to_string(),
                link: true,
                search_order: TargetSearchOrder::LeastQualifiedFirst,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_data_variant_bare_var_is_refused_under_py_domain() {
        // Given — `var` is C-only, so a bare `:var:` role in a library whose
        // default domain is `py` doesn't resolve.
        let result = role_node(":var:`errno`", Domain::Py);
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":var:`errno`"),
            "{result:?}"
        );
    }
}
