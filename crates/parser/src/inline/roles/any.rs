//! The `:any:` role, which names a target without saying what kind of thing
//! it is.
//!
//! Flat under `roles/` for the reason `math.rs` is: it belongs to no domain —
//! it searches all of them — so its handler takes no `default_domain`. What it
//! resolves to is decided while rendering, against the merged project index;
//! this handler only reads the markup.

use rinx_ast::{InlineNode, InventorySelector, SourceFormat};

use crate::explicit_title::split_optional_title;
use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["any"],
    domains: &[],
    external: ExternalPrefix::Accepted,
    doc: "Reference whatever one target names: a label, a document, a term, an option or a domain object.",
};

/// Builds the `InlineNode` for an `:any:` role written in `format`.
///
/// A leading `!` turns the reference into a literal that is never looked up,
/// and — as Sphinx's `XRefRole` does it — that literal is everything after the
/// `!`, an angle-bracketed target included. A `~` gets no such treatment:
/// Sphinx's `:any:` does not shorten (it looks `~pkg.run` up verbatim, and
/// finds nothing), so neither does this.
pub(crate) fn handle_any_role(text: &MarkedText<'_>, format: SourceFormat) -> InlineNode {
    let content = text.marked();
    let (link, (display, target)) = match content.strip_prefix('!') {
        Some(text) => (false, (None, text.to_string())),
        None => (true, split_optional_title(content)),
    };
    InlineNode::AnyReference {
        display,
        target,
        link,
        span: None,
        inventory: InventorySelector::Any,
        format,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    fn any(display: Option<&str>, target: &str, link: bool) -> InlineNode {
        InlineNode::AnyReference {
            display: display.map(str::to_string),
            target: target.to_string(),
            link,
            span: None,
            inventory: InventorySelector::Any,
            format: SourceFormat::Rst,
        }
    }

    #[test]
    fn test_handle_any_role_leaves_a_bare_target_untitled() {
        // Given / When
        let node = role_node(":any:`pkg.run`", Domain::Py);

        // Then
        assert_eq!(node, any(None, "pkg.run", true));
    }

    #[test]
    fn test_handle_any_role_splits_an_explicit_title() {
        // Given / When
        let node = role_node(":any:`Installing <install>`", Domain::Py);

        // Then
        assert_eq!(node, any(Some("Installing"), "install", true));
    }

    #[test]
    fn test_handle_any_role_turns_a_bang_prefix_into_an_unlinked_literal() {
        // Given / When
        let node = role_node(":any:`!pkg.run`", Domain::Py);

        // Then
        assert_eq!(node, any(None, "pkg.run", false));
    }

    #[test]
    fn test_handle_any_role_splits_no_title_off_an_unlinked_text() {
        // Given / When
        let node = role_node(":any:`!Run it <pkg.run>`", Domain::Py);

        // Then
        assert_eq!(node, any(None, "Run it <pkg.run>", false));
    }

    #[test]
    fn test_handle_any_role_keeps_a_tilde_and_call_parens_in_the_target() {
        // Given — neither is markup to `:any:` itself
        // When
        let tilde = role_node(":any:`~pkg.run`", Domain::Py);
        let parens = role_node(":any:`run()`", Domain::Py);

        // Then
        assert_eq!(tilde, any(None, "~pkg.run", true));
        assert_eq!(parens, any(None, "run()", true));
    }

    #[test]
    fn test_handle_any_role_records_the_format_it_is_written_in() {
        for format in SourceFormat::ALL {
            // Given / When
            let node = handle_any_role(&MarkedText::verbatim("a"), format);

            // Then
            let InlineNode::AnyReference { format: found, .. } = node else {
                panic!("an any reference: {node:?}");
            };
            assert_eq!(found, format);
        }
    }

    /// The single inline node `input` parses to, through the whole pipeline.
    fn only_inline(input: &str) -> InlineNode {
        let doc = crate::parse_document("test.rst", input);
        let rinx_ast::Node::Paragraph {
            content: inlines, ..
        } = &doc.nodes[0]
        else {
            panic!("expected a paragraph, got {:?}", doc.nodes[0]);
        };
        assert_eq!(inlines.len(), 1, "{inlines:?}");
        inlines[0].clone()
    }

    #[test]
    fn test_parse_places_an_any_role_at_its_source_position() {
        // Given / When
        let doc = crate::parse_document("test.rst", "See :any:`install` here.");

        // Then
        let rinx_ast::Node::Paragraph {
            content: inlines, ..
        } = &doc.nodes[0]
        else {
            panic!("expected a paragraph, got {:?}", doc.nodes[0]);
        };
        assert_eq!(
            inlines[1].span(),
            Some(rinx_ast::Span::new(
                rinx_ast::Position::new(1, 5),
                rinx_ast::Position::new(1, 19)
            ))
        );
    }

    #[test]
    fn test_parse_reads_an_external_prefix_on_an_any_role() {
        // Given / When
        let external = only_inline(":external:any:`dict`");
        let named = only_inline(":external+python:any:`dict`");

        // Then
        assert!(matches!(
            external,
            InlineNode::AnyReference {
                inventory: InventorySelector::ExternalOnly,
                ..
            }
        ));
        assert!(matches!(
            named,
            InlineNode::AnyReference {
                inventory: InventorySelector::Named(_),
                ..
            }
        ));
    }

    #[test]
    fn test_parse_unescapes_an_any_role_target() {
        // Given — an escaped `!` is text, not the suppression prefix
        // When
        let node = only_inline(r":any:`\!odd`");

        // Then
        assert!(matches!(
            node,
            InlineNode::AnyReference { ref target, link: true, .. } if target == "!odd"
        ));
    }
}
