use rinx_ast::{Domain, InlineNode, ObjectType};

use crate::inline::backquotes::backquoted_text;
use crate::inline::regexes::STRUCT_ROLE_REGEX;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

use super::super::target::{parse_domain_object_target, written_domain};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["struct"],
    domains: &[Domain::C],
    external: ExternalPrefix::Accepted,
    doc: "Reference a C struct.",
};

/// Builds the `InlineNode` for a matched `:struct:`/`:c:struct:` role,
/// or `None` if the role doesn't resolve for the given
/// domain (`struct` is C-only, like `macro`).
pub(crate) fn handle_struct_match(m_str: &str, default_domain: Domain) -> Option<InlineNode> {
    let caps = STRUCT_ROLE_REGEX.captures(m_str).unwrap();
    let domain = written_domain(&caps, default_domain);
    let object_type = ObjectType::from_role_name(domain, "struct")?;
    Some(parse_domain_object_target(backquoted_text(m_str), domain).into_inline_node(object_type))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use crate::inline::dispatch::handle_inline_match;
    use rinx_ast::TargetSearchOrder;

    #[test]
    fn test_handle_struct_match_resolves_via_explicit_c_domain() {
        let result = handle_struct_match(":c:struct:`Data`", Domain::Py).unwrap();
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
    fn test_handle_struct_match_resolves_bare_role_via_default_domain() {
        let result = handle_struct_match(":struct:`Data`", Domain::C).unwrap();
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
    fn test_handle_struct_match_answers_none_when_domain_lacks_struct_role() {
        let result = handle_struct_match(":struct:`Data`", Domain::Py);
        assert_eq!(result, None);
    }
    #[test]
    fn test_handle_inline_match_struct_variant_dispatches_through_handle_inline_match() {
        let result = handle_inline_match(
            "struct",
            ":c:struct:`Data`",
            None,
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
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
