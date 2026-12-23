use rinx_ast::{Domain, InlineNode, ObjectType};

use crate::inline::backquotes::backquoted_text;
use crate::inline::regexes::MACRO_ROLE_REGEX;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

use super::super::target::{parse_domain_object_target, written_domain};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["macro"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C macro.",
};

/// Builds the `InlineNode` for a matched `:macro:`/`:c:macro:` role, or
/// `None` if the role doesn't resolve for the given domain
/// (`macro` is C-only, unlike the Python-only roles).
pub(crate) fn handle_macro_match(m_str: &str, default_domain: Domain) -> Option<InlineNode> {
    let caps = MACRO_ROLE_REGEX.captures(m_str).unwrap();
    let domain = written_domain(&caps, default_domain);
    let object_type = ObjectType::from_role_name(domain, "macro")?;
    Some(parse_domain_object_target(backquoted_text(m_str), domain).into_inline_node(object_type))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use crate::inline::dispatch::handle_inline_match;
    use rinx_ast::TargetSearchOrder;

    #[test]
    fn test_handle_macro_match_resolves_via_explicit_c_domain() {
        let result = handle_macro_match(":c:macro:`MAX`", Domain::Py).unwrap();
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
    fn test_handle_macro_match_resolves_bare_role_via_default_domain() {
        let result = handle_macro_match(":macro:`MAX`", Domain::C).unwrap();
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
    fn test_handle_macro_match_answers_none_when_domain_lacks_macro_role() {
        let result = handle_macro_match(":macro:`MAX`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_macro_match_bang_prefix_suppresses_link() {
        let result = handle_macro_match(":macro:`!MAX`", Domain::C).unwrap();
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
    fn test_handle_macro_match_tilde_prefix_shortens_display() {
        let result = handle_macro_match(":macro:`~pkg.MAX`", Domain::C).unwrap();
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
    fn test_handle_inline_match_macro_variant_bare_uses_default_domain() {
        let result = handle_inline_match(
            "macro",
            ":macro:`MAX`",
            None,
            Domain::C,
            &ParseCtx::with_domain(Domain::Py),
        );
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
    fn test_handle_inline_match_macro_variant_is_refused_when_unresolvable() {
        let result = handle_inline_match(
            "macro",
            ":macro:`MAX`",
            None,
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
        assert!(
            matches!(&result, InlineNode::RefusedRole { text, .. } if text == ":macro:`MAX`"),
            "{result:?}"
        );
    }
    #[test]
    fn test_handle_macro_match_strips_call_parens() {
        // Given / When — `Doc/whatsnew/2.6.rst` references function-like
        // macros as :c:macro:`PyModule_AddIntMacro()`.
        let result = handle_macro_match(":c:macro:`MAX()`", Domain::C).unwrap();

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
