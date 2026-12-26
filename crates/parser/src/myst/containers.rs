//! Blocks around others that `CommonMark` does not have: alerts, and fences of
//! colons that name no directive.

use rinx_ast::{AdmonitionKind, Directive, Node};
use rinx_markdown::{Alert, AlertKind, Block, Fence};

use super::blocks::Lowering;
use super::code::first_word;
use crate::context::ParseCtx;
use crate::directives::parse_fence_blocks;

impl Lowering<'_, '_> {
    /// The callout `alert`, which is `block`, becomes: that of the directive of
    /// its name.
    pub(super) fn alert(&mut self, block: &Block, alert: &Alert, ctx: &ParseCtx<'_>) -> Node {
        Node::directive(Directive::Admonition {
            kind: admonition_kind(alert.kind),
            title: None,
            collapsible: None,
            body: self.contained(&alert.blocks, block.lines.end, ctx),
            classes: Vec::new(),
            name: None,
        })
    }

    /// The blocks between the colons of `fence`. The first word behind them is
    /// a class, and the rest means nothing, as with MyST-Parser.
    pub(super) fn colon_container(&mut self, fence: &Fence, ctx: &ParseCtx<'_>) -> Node {
        let class = first_word(fence.info.text);
        Node::directive(Directive::Container {
            classes: (!class.is_empty())
                .then(|| class.to_string())
                .into_iter()
                .collect(),
            body: parse_fence_blocks(fence, self.section_levels, self.diagnostics, ctx),
        })
    }
}

/// The admonition an alert of `kind` is drawn as.
const fn admonition_kind(kind: AlertKind) -> AdmonitionKind {
    match kind {
        AlertKind::Note => AdmonitionKind::Note,
        AlertKind::Tip => AdmonitionKind::Tip,
        AlertKind::Important => AdmonitionKind::Important,
        AlertKind::Warning => AdmonitionKind::Warning,
        AlertKind::Caution => AdmonitionKind::Caution,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{extended, extended_reported, text};

    /// The kind and the number of blocks of the only node of `source`, an
    /// admonition.
    fn admonition(source: &str) -> (AdmonitionKind, usize) {
        match extended(source).as_slice() {
            [
                Node::Directive {
                    directive: Directive::Admonition { kind, body, .. },
                    ..
                },
            ] => (*kind, body.len()),
            nodes => panic!("an admonition: {nodes:?}"),
        }
    }

    /// The classes and the blocks of the only node of `source`, a container.
    fn container(source: &str) -> (Vec<String>, Vec<Node>) {
        match extended(source).as_slice() {
            [
                Node::Directive {
                    directive: Directive::Container { classes, body },
                    ..
                },
            ] => (classes.clone(), body.clone()),
            nodes => panic!("a container: {nodes:?}"),
        }
    }

    #[test]
    fn test_an_alert_is_the_admonition_of_its_name() {
        // Given
        for (alert, directive) in [
            ("> [!NOTE]\n> a\n>\n> b\n", "```{note}\na\n\nb\n```\n"),
            ("> [!Tip]\n", "```{tip}\n```\n"),
            ("> [!IMPORTANT]\n> - a\n", "```{important}\n- a\n```\n"),
            ("> [!WARNING]\n> > a\n", "```{warning}\n> a\n```\n"),
            ("> [!CAUTION]\n> *a*\n", "```{caution}\n*a*\n```\n"),
        ] {
            // When / Then
            assert_eq!(extended(alert), extended(directive), "{alert}");
        }
        assert_eq!(admonition("> [!tip]\n> a\n"), (AdmonitionKind::Tip, 1));
    }

    #[test]
    fn test_admonition_kind_keeps_the_name() {
        assert_eq!(admonition_kind(AlertKind::Caution).as_str(), "caution");
        assert_eq!(admonition_kind(AlertKind::Important).as_str(), "important");
    }

    #[test]
    fn test_a_fence_of_colons_holds_blocks() {
        // Given
        let paragraph = |content: &str| Node::paragraph(vec![text(content)]);

        // When / Then
        assert_eq!(container(":::\n:::\n"), (vec![], vec![]));
        assert_eq!(
            container("::: .a  b\nc\n\nd\n:::\n"),
            (vec![".a".to_string()], vec![paragraph("c"), paragraph("d")])
        );
        let (_, nested) = container("::::a\n:::b\nc\n:::\nd\n::::\n");
        assert_eq!(nested[1], paragraph("d"));
    }

    #[test]
    fn test_what_stands_in_a_fence_of_colons_is_reported_where_it_is() {
        // Given — behind a mark of a quote and a tab, too
        let text = "::: a\nb {x}`y`\n:::\n\n> :::\n>c {x}`y`\n>\n> \t{x}`y`\n> :::\n";

        // When
        let reported = extended_reported(text);

        // Then
        let role = "interpreted.unknown-role";
        assert_eq!(reported, [(role, 2, 3), (role, 6, 4)]);
    }

    #[test]
    fn test_a_fence_of_colons_knows_the_link_definitions_of_the_page() {
        // Given — one that is written in it comes after what is around it was
        // read, as in MyST-Parser
        let link = |nodes: &[Node]| rinx_ast::inline_plain_text(&inline_of(nodes));
        let known = ":::\n[a]\n:::\n\n[a]: https://example.org\n";
        let unknown = ":::\n[a]: https://example.org\n:::\n\n[a]\n";

        // When / Then
        assert_eq!(link(&container(known).1), "a");
        assert_eq!(link(&extended(unknown)[1..]), "[a]");
    }

    /// The markup of the only node of `nodes`, a paragraph.
    fn inline_of(nodes: &[Node]) -> Vec<rinx_ast::InlineNode> {
        let [Node::Paragraph { content, .. }] = nodes else {
            panic!("a paragraph: {nodes:?}");
        };
        content.clone()
    }

    #[test]
    fn test_no_section_or_front_matter_is_in_a_container() {
        // Given
        let text = "# a\n\n:::\n---\nb: c\n---\n\n## d\n:::\n\n> [!NOTE]\n> ## e\n";

        // When
        let nodes = extended(text);

        // Then
        let mut slugs = Vec::new();
        rinx_ast::walk_nodes(&nodes, &mut |node| {
            if let Node::Heading { .. } = node {
                slugs.push(());
            }
        });
        assert_eq!(nodes.len(), 3);
        assert_eq!(slugs.len(), 1);
    }
}
