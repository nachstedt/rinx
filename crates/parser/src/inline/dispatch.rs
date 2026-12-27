//! Turning one role into its [`InlineNode`]: from what its name means
//! ([`resolve_role`]) to the handler in [`super::roles`] that builds it.
//!
//! The explicit-title (`Display text <target>`) split every role that supports
//! one shares used to live here; it moved to [`crate::explicit_title`] once
//! `.. toctree::` needed the same syntax on its entry lines.

use rinx_ast::{Domain, InlineNode, InventorySelector};

use crate::context::ParseCtx;

use super::escapes::MarkedText;
use super::role_invocation::{ResolvedRole, RoleInvocation, resolve_role};
use super::role_table::FixedRole;
use super::roles::any::handle_any_role;
use super::roles::code::handle_code_role;
use super::roles::custom::handle_custom_role;
use super::roles::doc::handle_doc_role;
use super::roles::download::handle_download_role;
use super::roles::entity::handle_entity_role;
use super::roles::index::handle_index_role;
use super::roles::math::{handle_eq_role, handle_math_role};
use super::roles::numref::handle_numref_role;
use super::roles::pep_reference::handle_pep_reference_role;
use super::roles::registry::handle_registry_role;
use super::roles::rfc_reference::handle_rfc_reference_role;
use super::roles::script::script_node;
use super::roles::std_::option::handle_option_role;
use super::roles::std_::program::handle_program_role;
use super::roles::std_::ref_::handle_ref_role;
use super::roles::std_::term::handle_term_role;
use super::roles::target::{parse_callable_target, parse_domain_object_target};
use super::roles::title_reference::handle_title_reference_role;
use super::unknown_role::refused_unknown_role;

/// The node of `role`, in a document whose default domain is
/// `default_domain`. Its text still holds escape markers, as every node's does
/// until the end of the scan (`unescape_node`).
pub(super) fn handle_role(
    role: &RoleInvocation<'_>,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    let resolved = resolve_role(role.name, default_domain, ctx);
    handle_resolved_role(resolved, role, default_domain, ctx)
}

/// The node of the role `name` applied to `text`, in which nothing is escaped,
/// as in Markdown. `source` is the whole construct as written.
pub(crate) fn verbatim_role_node(
    name: &str,
    text: &str,
    source: &str,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    let role = RoleInvocation {
        name,
        text: MarkedText::verbatim(text),
        source: MarkedText::verbatim(source),
    };
    handle_role(&role, ctx.default_domain, ctx)
}

/// The node of `role`, whose name means `resolved`.
///
/// A role nothing answers to is refused: the whole-document pass reports it,
/// by its name, and it is shown as written. One the library ignores shows its
/// text, as docutils' generic role does.
pub(super) fn handle_resolved_role(
    resolved: ResolvedRole,
    role: &RoleInvocation<'_>,
    default_domain: Domain,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    match resolved {
        ResolvedRole::Fixed(fixed, inventory) => {
            let node = handle_fixed_role(fixed, role, &inventory, ctx);
            apply_inventory_selector(node, inventory)
        }
        ResolvedRole::Entity(name) => handle_entity_role(name, &role.text),
        ResolvedRole::Custom(definition) => handle_custom_role(definition, &role.text),
        ResolvedRole::Ignored => InlineNode::Text(role.text.marked().to_string()),
        ResolvedRole::Unknown => refused_unknown_role(&role.source, role.name, default_domain),
    }
}

/// The node of `role`, which is `fixed` in the role table, before the
/// `inventory` its prefix asks for is recorded on it.
fn handle_fixed_role(
    fixed: FixedRole,
    role: &RoleInvocation<'_>,
    inventory: &InventorySelector,
    ctx: &ParseCtx<'_>,
) -> InlineNode {
    let text = &role.text;
    match fixed {
        FixedRole::Ref => handle_ref_role(text),
        FixedRole::Any => handle_any_role(text, ctx.format()),
        FixedRole::Doc => handle_doc_role(text),
        FixedRole::Download => handle_download_role(text),
        FixedRole::Numref => handle_numref_role(text, inventory),
        FixedRole::Program => handle_program_role(text),
        FixedRole::Term => handle_term_role(text),
        FixedRole::Math => handle_math_role(text),
        FixedRole::Equation => handle_eq_role(text),
        FixedRole::Code => handle_code_role(text),
        FixedRole::Script(position) => script_node(position, text, Vec::new()),
        FixedRole::TitleReference => handle_title_reference_role(text),
        FixedRole::Registry(registry) => handle_registry_role(registry, text, &role.source),
        FixedRole::PepReference => handle_pep_reference_role(text, &role.source),
        FixedRole::RfcReference => handle_rfc_reference_role(text, &role.source),
        FixedRole::Index => handle_index_role(text, &role.source),
        FixedRole::Option => handle_option_role(text),
        FixedRole::Object(object_type) => {
            let target = if object_type.is_callable() {
                parse_callable_target(text, object_type.domain(), ctx.parser_config())
            } else {
                parse_domain_object_target(text, object_type.domain())
            };
            target.into_inline_node(object_type)
        }
    }
}

/// Records `selector` on a cross-reference node. Any other node — a refused
/// role, say — is returned unchanged, since it has nothing to resolve.
fn apply_inventory_selector(node: InlineNode, selector: InventorySelector) -> InlineNode {
    match node {
        InlineNode::Reference {
            display,
            target,
            link,
            span,
            ..
        } => InlineNode::Reference {
            display,
            target,
            link,
            span,
            inventory: selector,
        },
        InlineNode::AnyReference {
            display,
            target,
            link,
            span,
            format,
            ..
        } => InlineNode::AnyReference {
            display,
            target,
            link,
            span,
            inventory: selector,
            format,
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
            link,
            span,
            ..
        } => InlineNode::TermReference {
            display,
            term,
            link,
            span,
            inventory: selector,
        },
        InlineNode::OptionReference {
            display,
            target,
            link,
            span,
            ..
        } => InlineNode::OptionReference {
            display,
            target,
            link,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document_roles::{CustomRole, DocumentRoles};
    use crate::inline::escapes::MarkedText;
    use crate::inline::role_table::role_specs;
    use crate::inline::test_support::role_node;
    use crate::inline::text::unescape_node;
    use crate::{IgnoredRoles, ParserConfig};
    use rinx_ast::{IndexEntry, InventoryName, ScriptPosition};
    use rinx_entity::{NoReservedNames, load_schema};

    /// The finished node of the role `name` applied to `text` in a format
    /// without escapes, written as `{name}` and the text in backquotes.
    fn verbatim_node(name: &str, text: &str) -> InlineNode {
        verbatim_node_under(name, text, &ParseCtx::with_domain(Domain::Py))
    }

    /// [`verbatim_node`] in the document `ctx` parses.
    fn verbatim_node_under(name: &str, text: &str, ctx: &ParseCtx<'_>) -> InlineNode {
        let source = format!("{{{name}}}`{text}`");
        let role = RoleInvocation {
            name,
            text: MarkedText::verbatim(text),
            source: MarkedText::verbatim(&source),
        };
        unescape_node(handle_role(&role, Domain::Py, ctx))
    }

    #[test]
    fn test_handle_role_keeps_every_backslash_of_a_text_without_escapes() {
        // Given — the roles of the table, and one of every other kind
        let written = r"a\ b\*\\";
        let json = serde_json::to_string(written).unwrap();
        let schema = load_schema(
            "[[entity_type]]\nname = \"req\"\n\n[[role]]\nname = \"req\"\n",
            &NoReservedNames,
        )
        .unwrap();
        let roles = DocumentRoles::default();
        roles.define(
            "chem",
            CustomRole::Script {
                position: ScriptPosition::Subscript,
                classes: Vec::new(),
            },
        );
        let config = ParserConfig {
            ignored_roles: IgnoredRoles::new(vec!["gh".to_string()]).unwrap(),
            ..ParserConfig::default()
        };
        let ctx = ParseCtx::with_domain(Domain::Py)
            .with_schema(&schema)
            .with_parser_config(&config);
        let ctx = ctx.with_document_roles(&roles);
        let others = ["entity", "req", "chem", "gh"].map(str::to_string);

        for name in role_specs()
            .flat_map(|spec| spec.spellings(Domain::Py))
            .chain(others)
            .filter(|name| !READS_AN_IDENTIFIER.contains(&name.as_str()))
        {
            // When
            let node = verbatim_node_under(&name, written, &ctx);

            // Then — whatever the role makes of it
            assert!(
                !matches!(node, InlineNode::RefusedRole { .. }),
                "{name}: {node:?}"
            );
            let shown = serde_json::to_string(&node).unwrap();
            assert!(shown.contains(json.trim_matches('"')), "{name}: {shown}");
        }
    }

    /// The roles that refuse a text with a backslash, which is in no number.
    const READS_AN_IDENTIFIER: &[&str] =
        &["pep", "rfc", "cve", "cwe", "pep-reference", "rfc-reference"];

    #[test]
    fn test_handle_role_refuses_a_backslash_where_an_identifier_belongs() {
        for name in READS_AN_IDENTIFIER {
            // Given / When — the backslash is no escape, so none is dropped
            let node = verbatim_node(name, r"\8");

            // Then
            assert!(
                matches!(&node, InlineNode::RefusedRole { text, .. }
                    if *text == format!(r"{{{name}}}`\8`")),
                "{name}: {node:?}"
            );
        }
    }

    #[test]
    fn test_handle_role_keeps_every_backslash_in_an_index_entry_and_its_title() {
        // Given / When
        let bare = verbatim_node("index", r"a\*b");
        let titled = verbatim_node("index", r"a\*b <c\*d>");

        // Then
        let read = |node| match node {
            InlineNode::IndexReference { title, entries, .. } => (title, entries),
            node => panic!("no index entry: {node:?}"),
        };
        let term = |primary: &str| {
            vec![IndexEntry::Term {
                primary: primary.to_string(),
                subentry: None,
                main: false,
            }]
        };
        assert_eq!(read(bare), (r"a\*b".to_string(), term(r"a\*b")));
        assert_eq!(read(titled), (r"a\*b".to_string(), term(r"c\*d")));
    }

    #[test]
    fn test_handle_role_reads_an_escaped_prefix_in_rst_only() {
        // Given / When
        let escaped = unescape_node(role_node(r":doc:`\!a`", Domain::Py));
        let verbatim = verbatim_node("doc", r"\!a");
        let suppressed = verbatim_node("doc", "!a");

        // Then
        let target = |node| match node {
            InlineNode::DocReference { target, link, .. } => (target, link),
            node => panic!("no document reference: {node:?}"),
        };
        assert_eq!(target(escaped), ("!a".to_string(), true));
        assert_eq!(target(verbatim), (r"\!a".to_string(), true));
        assert_eq!(target(suppressed), ("a".to_string(), false));
    }

    /// One name of every kind of role that names something to link.
    const REFERENCES: &[&str] = &[
        "ref",
        "external:ref",
        "term",
        "option",
        "eq",
        "doc",
        "any",
        "numref",
        "download",
        "entity",
        "py:class",
        "c:macro",
    ];

    #[test]
    fn test_handle_role_links_no_reference_that_starts_with_a_bang() {
        for name in REFERENCES {
            for text in ["x", "x  y", "Title <x>", "~a.x", ""] {
                // Given / When
                let node = verbatim_node(name, &format!("!{text}"));

                // Then — all of the text is shown
                assert!(!node.renders_as_link(), "{name}: {node:?}");
                assert_eq!(rinx_ast::inline_plain_text(&[node]), text, "{name}");
            }
        }
    }

    #[test]
    fn test_handle_role_links_a_reference_whose_bang_is_escaped_or_within() {
        for name in REFERENCES {
            // Given / When / Then
            for text in [r"\!x", "x!", "%s <!x>"] {
                let node = role_node(&format!(":{name}:`{text}`"), Domain::Py);
                assert!(node.renders_as_link(), "{name} {text}: {node:?}");
            }
        }
    }

    #[test]
    fn test_handle_role_quotes_the_source_it_is_given() {
        // Given / When / Then — for an unknown role and a refused text
        for (name, text) in [("nope", r"a\b"), ("pep", "x")] {
            let node = verbatim_node(name, text);
            assert!(
                matches!(&node, InlineNode::RefusedRole { text: shown, .. }
                    if *shown == format!("{{{name}}}`{text}`")),
                "{node:?}"
            );
        }
    }

    #[test]
    fn test_handle_role_hands_the_configuration_to_callables_only() {
        // Given
        let config = ParserConfig {
            add_function_parentheses: false,
            ..ParserConfig::default()
        };
        let ctx = ParseCtx::with_domain(Domain::Py).with_parser_config(&config);
        let displayed = |name| {
            let role = RoleInvocation {
                name,
                text: MarkedText::verbatim("x()"),
                source: MarkedText::verbatim(""),
            };
            match handle_role(&role, Domain::Py, &ctx) {
                InlineNode::DomainObjectReference { display, .. } => display,
                node => panic!("no reference: {node:?}"),
            }
        };

        // When / Then
        assert_eq!(displayed("func"), "x");
        assert_eq!(displayed("meth"), "x");
        assert_eq!(displayed("class"), "x()");
    }

    #[test]
    fn test_handle_role_records_what_an_external_prefix_asks_for() {
        // Given / When
        let node = role_node(":external+numpy:py:class:`ndarray`", Domain::Py);

        // Then
        let InlineNode::DomainObjectReference { inventory, .. } = node else {
            panic!("no reference: {node:?}");
        };
        assert_eq!(
            inventory,
            InventorySelector::Named(InventoryName::new("numpy").unwrap())
        );
    }

    #[test]
    fn test_handle_role_refuses_a_name_nothing_defines() {
        // Given / When
        let node = role_node(":nope:`x`", Domain::Py);

        // Then
        assert!(matches!(node, InlineNode::RefusedRole { .. }), "{node:?}");
    }

    #[test]
    fn test_apply_inventory_selector_sets_it_on_a_reference() {
        // Given
        let node = InlineNode::Reference {
            display: None,
            target: "x".to_string(),
            link: true,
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
    fn test_handle_role_ref_variant() {
        let result = role_node(":ref:`target`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::Reference {
                display: None,
                target: "target".to_string(),
                link: true,
                span: None,
                inventory: InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_ref_variant_with_display_text() {
        let result = role_node(":ref:`GenericAlias <types-genericalias>`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::Reference {
                display: Some("GenericAlias".to_string()),
                target: "types-genericalias".to_string(),
                link: true,
                span: None,
                inventory: InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_role_program_variant() {
        let result = role_node(":program:`curl`", Domain::Py);
        assert_eq!(result, InlineNode::Program("curl".to_string()));
    }
}
