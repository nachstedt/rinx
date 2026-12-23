use rinx_ast::{Domain, InlineNode, ObjectType};

use crate::ParserConfig;
use crate::inline::backquotes::backquoted_text;
use crate::inline::regexes::METH_ROLE_REGEX;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

use super::super::target::{parse_callable_target, written_domain};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["meth"],
    domains: &[Domain::Py],
    external: ExternalPrefix::Accepted,
    doc: "Reference a method of a Python class.",
};

/// Builds the `InlineNode` for a matched `:meth:`/`:py:meth:` role, or
/// `None` if the role doesn't resolve for the given domain
/// (`meth` is Python-only, like `mod`/`data`).
pub(crate) fn handle_meth_match(
    m_str: &str,
    default_domain: Domain,
    config: &ParserConfig,
) -> Option<InlineNode> {
    let caps = METH_ROLE_REGEX.captures(m_str).unwrap();
    let domain = written_domain(&caps, default_domain);
    let object_type = ObjectType::from_role_name(domain, "meth")?;
    Some(
        parse_callable_target(backquoted_text(m_str), domain, config).into_inline_node(object_type),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::TargetSearchOrder;

    #[test]
    fn test_handle_meth_match_resolves_meth_role() {
        let result =
            handle_meth_match(":meth:`greet`", Domain::Py, ParserConfig::empty_ref()).unwrap();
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
    fn test_handle_meth_match_answers_none_when_domain_lacks_meth_role() {
        let result = handle_meth_match(":meth:`greet`", Domain::C, ParserConfig::empty_ref());
        assert_eq!(result, None);
    }
}
