//! Turning one matched role into its [`InlineNode`]: the `kind`
//! dispatch.
//!
//! The explicit-title (`Display text <target>`) split every role that supports
//! one shares used to live here; it moved to [`crate::explicit_title`] once
//! `.. toctree::` needed the same syntax on its entry lines.

use rinx_ast::{Domain, InlineNode, InventoryName, InventorySelector};

use crate::ParserConfig;
use crate::context::ParseCtx;

use super::backquotes::backquoted_text;
use super::named_role::written_role_name;
use super::regexes::EXTERNAL_PREFIX_REGEX;
use super::roles::any::handle_any_match;
use super::roles::c::macro_::handle_macro_match;
use super::roles::c::struct_::handle_struct_match;
use super::roles::c::type_::handle_type_match;
use super::roles::c::union::handle_union_match;
use super::roles::code::handle_code_match;
use super::roles::custom::handle_custom_role_match;
use super::roles::doc::handle_doc_match;
use super::roles::download::handle_download_match;
use super::roles::entity::handle_entity_role_match;
use super::roles::index::handle_index_match;
use super::roles::math::{handle_eq_match, handle_math_match};
use super::roles::numref::handle_numref_match;
use super::roles::pep_reference::handle_pep_reference_match;
use super::roles::py::attr::handle_attr_match;
use super::roles::py::class::handle_class_match;
use super::roles::py::data::{handle_data_match, handle_member_match};
use super::roles::py::exc::handle_exc_match;
use super::roles::py::func::handle_func_match;
use super::roles::py::meth::handle_meth_match;
use super::roles::py::mod_::handle_mod_match;
use super::roles::registry::handle_registry_match;
use super::roles::rfc_reference::handle_rfc_reference_match;
use super::roles::script::handle_script_match;
use super::roles::std_::option::handle_option_match;
use super::roles::std_::program::handle_program_match;
use super::roles::std_::ref_::handle_ref_match;
use super::roles::std_::term::handle_term_match;
use super::roles::title_reference::handle_title_reference_match;
use super::unknown_role::refused_unknown_role;

pub(super) fn handle_inline_match(
    kind: &str,
    m_str: &str,
    node_opt: Option<InlineNode>,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    let node = build_inline_node(kind, m_str, node_opt, default_domain, ctx);
    apply_inventory_selector(node, inventory_selector(m_str))
}

/// What a role's `external:`/`external+name:` prefix asks for — every role
/// that may carry one shares the one prefix pattern, so it is read here once
/// rather than by each role's handler.
fn inventory_selector(m_str: &str) -> InventorySelector {
    match EXTERNAL_PREFIX_REGEX.captures(m_str) {
        None => InventorySelector::Any,
        Some(caps) => match caps.name("inventory") {
            // The prefix pattern admits only what `InventoryName` accepts, so
            // the fallback is unreachable; degrading to "any inventory" is
            // still better than a panic in a parser that must not have one.
            Some(name) => InventoryName::new(name.as_str())
                .map_or(InventorySelector::ExternalOnly, InventorySelector::Named),
            None => InventorySelector::ExternalOnly,
        },
    }
}

/// Records `selector` on a cross-reference node. Any other node — a refused
/// role, say — is returned unchanged, since it has nothing to resolve.
fn apply_inventory_selector(node: InlineNode, selector: InventorySelector) -> InlineNode {
    match node {
        InlineNode::Reference {
            display,
            target,
            span,
            ..
        } => InlineNode::Reference {
            display,
            target,
            span,
            inventory: selector,
        },
        InlineNode::AnyReference {
            display,
            target,
            link,
            span,
            ..
        } => InlineNode::AnyReference {
            display,
            target,
            link,
            span,
            inventory: selector,
        },
        InlineNode::DocReference {
            display,
            target,
            link,
            span,
            ..
        } => InlineNode::DocReference {
            display,
            target,
            link,
            span,
            inventory: selector,
        },
        InlineNode::TermReference {
            display,
            term,
            span,
            ..
        } => InlineNode::TermReference {
            display,
            term,
            span,
            inventory: selector,
        },
        InlineNode::OptionReference {
            display,
            target,
            span,
            ..
        } => InlineNode::OptionReference {
            display,
            target,
            span,
            inventory: selector,
        },
        InlineNode::DomainObjectReference {
            object_type,
            name,
            display,
            link,
            search_order,
            span,
            ..
        } => InlineNode::DomainObjectReference {
            object_type,
            name,
            display,
            link,
            search_order,
            span,
            inventory: selector,
        },
        other => other,
    }
}

/// The text of a ``:name:`text` `` whose name the library's parse
/// configuration ignores, as plain text — what docutils' generic role shows —
/// or `None` when it does not ignore it.
fn ignored_role_text(m_str: &str, ctx: &ParseCtx<'_>) -> Option<InlineNode> {
    ctx.ignores_role(written_role_name(m_str))
        .then(|| InlineNode::Text(backquoted_text(m_str).to_string()))
}

/// The node of a role whose name no fixed role of the document answers to.
///
/// The schema is asked first, so a custom role can never take over an entity
/// role, a name `.. role::` refuses. A role neither knows shows its text when
/// the library ignores it, and is refused otherwise: the whole-document pass
/// reports it, by its name, and it is shown as written.
fn named_role_node(m_str: &str, default_domain: Domain, ctx: &ParseCtx<'_>) -> InlineNode {
    handle_entity_role_match(m_str, ctx.schema)
        .or_else(|| handle_custom_role_match(m_str, ctx.document_roles()))
        .or_else(|| ignored_role_text(m_str, ctx))
        .unwrap_or_else(|| refused_unknown_role(m_str, written_role_name(m_str), default_domain))
}

/// How a domain-object role becomes its node: from the text matched, the
/// default domain and, where the role's title depends on it, the library's
/// parse configuration.
#[derive(Clone, Copy)]
enum DomainRoleHandler {
    /// A role showing the name as it is written.
    Named(fn(&str, Domain) -> Option<InlineNode>),
    /// A role naming something to call, shown with a `()` unless the
    /// configuration turns that off.
    Callable(fn(&str, Domain, &ParserConfig) -> Option<InlineNode>),
}

impl DomainRoleHandler {
    fn node(
        self,
        m_str: &str,
        default_domain: Domain,
        config: &ParserConfig,
    ) -> Option<InlineNode> {
        match self {
            Self::Named(handler) => handler(m_str, default_domain),
            Self::Callable(handler) => handler(m_str, default_domain, config),
        }
    }
}

/// The handler of the domain-object role `kind`, or `None` for any other kind.
///
/// It answers `None` for a role the domain it is written in lacks: a pattern
/// matches the bare name whatever the default domain, so a bare `:macro:` in
/// a `py` document gets here though only `c` has it.
fn domain_role_handler(kind: &str) -> Option<DomainRoleHandler> {
    let of_name = match kind {
        "func" => return Some(DomainRoleHandler::Callable(handle_func_match)),
        "meth" => return Some(DomainRoleHandler::Callable(handle_meth_match)),
        "mod" => handle_mod_match,
        "data" => handle_data_match,
        "member" => handle_member_match,
        "class" => handle_class_match,
        "attr" => handle_attr_match,
        "exc" => handle_exc_match,
        "macro" => handle_macro_match,
        "struct" => handle_struct_match,
        "union" => handle_union_match,
        "type" => handle_type_match,
        _ => return None,
    };
    Some(DomainRoleHandler::Named(of_name))
}

/// Whether `m_str`, matched by the pattern of `kind`, is written bare though
/// the default domain has no such role, so that it is none of the fixed ones.
pub(super) fn is_of_another_domain(kind: &str, m_str: &str, default_domain: Domain) -> bool {
    domain_role_handler(kind).is_some_and(|handler| {
        handler
            .node(m_str, default_domain, ParserConfig::empty_ref())
            .is_none()
    })
}

/// The reference of an entity role the schema declares with capitals, written
/// exactly so. A `:Term:` the project declares is its own, though any other
/// spelling of it is Sphinx's `:term:`.
fn capitalized_entity_role(m_str: &str, ctx: &ParseCtx<'_>) -> Option<InlineNode> {
    let name = written_role_name(m_str);
    let is_declared = name.contains(char::is_uppercase)
        && ctx.schema.roles().iter().any(|role| role.name == name);
    is_declared
        .then(|| handle_entity_role_match(m_str, ctx.schema))
        .flatten()
}

/// Builds the node for one matched role, dispatching on its `kind`.
fn build_inline_node(
    kind: &str,
    m_str: &str,
    node_opt: Option<InlineNode>,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    if let Some(node) = capitalized_entity_role(m_str, ctx) {
        return node;
    }
    if let Some(handler) = domain_role_handler(kind) {
        return handler
            .node(m_str, default_domain, ctx.parser_config())
            .unwrap_or_else(|| named_role_node(m_str, default_domain, ctx));
    }
    match kind {
        "named_role" => named_role_node(m_str, default_domain, ctx),
        "inline" => node_opt.expect("inline node should be present"),
        "ref" => handle_ref_match(m_str),
        "any" => handle_any_match(m_str),
        "doc" => handle_doc_match(m_str),
        "download" => handle_download_match(m_str),
        "numref" => handle_numref_match(m_str),
        "registry" => handle_registry_match(m_str),
        "pep-reference" => handle_pep_reference_match(m_str),
        "rfc-reference" => handle_rfc_reference_match(m_str),
        "index" => handle_index_match(m_str),
        "program" => handle_program_match(m_str),
        "term" => handle_term_match(m_str),
        "option" => handle_option_match(m_str),
        "math" => handle_math_match(m_str),
        "code" => handle_code_match(m_str),
        "script" => handle_script_match(m_str),
        "title-reference" => handle_title_reference_match(m_str),
        "eq" => handle_eq_match(m_str),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_domain_role_handler_answers_for_domain_object_roles_only() {
        // Given / When / Then
        assert!(domain_role_handler("macro").is_some());
        assert!(domain_role_handler("ref").is_none());
        assert!(domain_role_handler("named_role").is_none());
    }

    #[test]
    fn test_domain_role_handler_node_hands_the_configuration_to_callables_only() {
        // Given
        let config = ParserConfig {
            add_function_parentheses: false,
            ..ParserConfig::default()
        };
        let displayed = |kind, m_str| {
            let handler = domain_role_handler(kind).expect("a domain role");
            match handler.node(m_str, Domain::Py, &config) {
                Some(InlineNode::DomainObjectReference { display, .. }) => display,
                node => panic!("no reference: {node:?}"),
            }
        };

        // When / Then
        assert_eq!(displayed("func", ":func:`x()`"), "x");
        assert_eq!(displayed("meth", ":meth:`x()`"), "x");
        assert_eq!(displayed("class", ":class:`x()`"), "x()");
    }

    #[test]
    fn test_is_of_another_domain_only_for_a_bare_role_the_default_domain_lacks() {
        // Given / When / Then
        assert!(is_of_another_domain("macro", ":macro:`x`", Domain::Py));
        assert!(!is_of_another_domain("macro", ":macro:`x`", Domain::C));
        assert!(!is_of_another_domain("macro", ":c:macro:`x`", Domain::Py));
        assert!(!is_of_another_domain("ref", ":ref:`x`", Domain::Py));
    }

    #[test]
    fn test_named_role_node_refuses_a_name_nothing_defines() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        let node = named_role_node(":nope:`x`", Domain::Py, &ctx);

        // Then
        assert!(matches!(node, InlineNode::RefusedRole { .. }), "{node:?}");
    }

    #[test]
    fn test_inventory_selector_is_any_without_a_prefix() {
        // Given / When / Then
        assert_eq!(inventory_selector(":ref:`x`"), InventorySelector::Any);
    }

    #[test]
    fn test_inventory_selector_reads_a_bare_external_prefix() {
        // Given / When / Then
        assert_eq!(
            inventory_selector(":external:ref:`x`"),
            InventorySelector::ExternalOnly
        );
    }

    #[test]
    fn test_inventory_selector_reads_a_named_external_prefix() {
        // Given / When / Then
        assert_eq!(
            inventory_selector(":external+numpy:py:class:`ndarray`"),
            InventorySelector::Named(InventoryName::new("numpy").unwrap())
        );
    }

    #[test]
    fn test_apply_inventory_selector_sets_it_on_a_reference() {
        // Given
        let node = InlineNode::Reference {
            display: None,
            target: "x".to_string(),
            span: None,
            inventory: InventorySelector::Any,
        };

        // When
        let node = apply_inventory_selector(node, InventorySelector::ExternalOnly);

        // Then
        assert!(matches!(
            node,
            InlineNode::Reference {
                inventory: InventorySelector::ExternalOnly,
                ..
            }
        ));
    }

    #[test]
    fn test_apply_inventory_selector_leaves_other_nodes_alone() {
        // Given — a role that fell back to plain text
        let node = InlineNode::Text(":class:`Greeter`".to_string());

        // When
        let result = apply_inventory_selector(node.clone(), InventorySelector::ExternalOnly);

        // Then
        assert_eq!(result, node);
    }

    #[test]
    fn test_handle_inline_match_inline_variant() {
        // Given
        let node = InlineNode::Emphasis("text".to_string());
        // When
        let result = handle_inline_match(
            "inline",
            "",
            Some(node.clone()),
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
        // Then
        assert_eq!(result, node);
    }
    #[test]
    fn test_handle_inline_match_ref_variant() {
        let result = handle_inline_match(
            "ref",
            ":ref:`target`",
            None,
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
        assert_eq!(
            result,
            InlineNode::Reference {
                display: None,
                target: "target".to_string(),
                span: None,
                inventory: InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_inline_match_ref_variant_with_display_text() {
        let result = handle_inline_match(
            "ref",
            ":ref:`GenericAlias <types-genericalias>`",
            None,
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
        assert_eq!(
            result,
            InlineNode::Reference {
                display: Some("GenericAlias".to_string()),
                target: "types-genericalias".to_string(),
                span: None,
                inventory: InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_inline_match_program_variant() {
        let result = handle_inline_match(
            "program",
            ":program:`curl`",
            None,
            Domain::Py,
            &ParseCtx::with_domain(Domain::Py),
        );
        assert_eq!(result, InlineNode::Program("curl".to_string()));
    }
}
