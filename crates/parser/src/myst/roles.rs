//! Roles, `` {name}`text` ``.

use rinx_ast::{InlineNode, TokenKind, TokenModifiers};
use rinx_markdown::{Role, ZeroBasedSpan};

use super::inlines::InlineText;
use crate::inline::{reference_range, verbatim_role_node};

impl InlineText<'_> {
    /// The node of `role`, written at `written`: what the role is in either
    /// format, applied to a text in which nothing is escaped.
    pub(super) fn role(&self, role: &Role, written: ZeroBasedSpan) -> InlineNode {
        let node = verbatim_role_node(&role.name, &role.content, &self.source(written), self.ctx);
        self.record_role(role, &node, written);
        node.with_span(self.span(written))
    }

    /// Records the names in `role`, read into `node`, for an editor: its own,
    /// with the braces around it, and what it leads to.
    fn record_role(&self, role: &Role, node: &InlineNode, written: ZeroBasedSpan) {
        let start = self.offset_of(written.start);
        let marker = start + "{}".len() + role.name.len();
        let name = self.span_of_bytes(start..marker);
        if matches!(node, InlineNode::Text(_)) && self.ctx.ignores_role(&role.name) {
            self.ctx.record_ignored_role(&role.name, name);
        }
        self.ctx
            .record_token(TokenKind::Role, TokenModifiers::NONE, name);
        if let Some(target) = reference_range(&role.content, node) {
            // The content is as long as it is written: a space stands for a
            // line ending.
            let content = marker + role.marker;
            let target = self.span_of_bytes(content + target.start..content + target.end);
            self.ctx
                .record_token(TokenKind::Reference, TokenModifiers::NONE, target);
        }
    }
}

#[cfg(test)]
mod tests {
    use rinx_ast::{Domain, inline_plain_text};
    use rinx_entity::{NoReservedNames, load_schema};

    use super::*;
    use crate::myst::test_support::{inlines, reported, text};
    use crate::{ParseCtx, load_parser_config, parse};

    /// The nodes of `rst`, a paragraph, without their places.
    fn rst(rst: &str) -> Vec<InlineNode> {
        crate::myst::test_support::paragraph_of("a.rst", rst)
    }

    /// A line and a column.
    type Place = (u32, u32);

    /// The names an editor colours in the Markdown `source`: the kind of each,
    /// and the lines and columns it spans.
    fn tokens(source: &str) -> Vec<(TokenKind, Place, Place)> {
        crate::blocks::parse_source_map("a.md", source)
            .syntax
            .tokens
            .iter()
            .map(|token| {
                let (start, end) = (token.span.start, token.span.end);
                (
                    token.kind,
                    (start.line, start.column),
                    (end.line, end.column),
                )
            })
            .collect()
    }

    #[test]
    fn test_a_role_is_what_it_is_in_rst() {
        // Given
        let pairs = [
            ("{ref}`a`", ":ref:`a`"),
            ("{ref}`a *b* <c>`", ":ref:`a *b* <c>`"),
            ("{PY:Func}`~a.b`", ":PY:Func:`~a.b`"),
            ("{external+inv:py:func}`a`", ":external+inv:py:func:`a`"),
            ("{sub}``a`b``", ":sub:`a\\`b`"),
            ("{numref}`Figure %s <a>`", ":numref:`Figure %s <a>`"),
            ("{term}`a\nb`", ":term:`a b`"),
        ];

        for (markdown, source) in pairs {
            // When / Then
            assert_eq!(inlines(markdown), rst(source), "{markdown}");
        }
    }

    #[test]
    fn test_nothing_is_escaped_in_the_text_of_a_role() {
        // Given / When / Then — nor are the blanks at its ends taken away
        assert_eq!(
            inlines("{math}`\\alpha\\ b` {program}` a\\*  `"),
            [
                InlineNode::Math {
                    latex: "\\alpha\\ b".to_string(),
                    display: false,
                    span: None
                },
                text(" "),
                InlineNode::Program(" a\\*  ".to_string()),
            ]
        );
    }

    #[test]
    fn test_an_unknown_role_is_shown_as_written_and_reported() {
        // Given
        let source = "a {pypi}`b\nc` {nope:x}``d ` e`` {kbd}`f`";

        // When / Then
        assert_eq!(inline_plain_text(&inlines(source)), source);
        assert_eq!(
            reported(source),
            [
                ("interpreted.unknown-role", 1, 3),
                ("interpreted.unknown-role", 2, 4),
                ("interpreted.unsupported-role", 2, 22),
            ]
        );
    }

    #[test]
    fn test_a_role_that_refuses_its_text_is_named_as_it_is_written() {
        // Given
        let source = "{pep}`x`";

        // When
        let diagnostics = crate::parse_document("a.md", source).diagnostics;

        // Then
        assert_eq!(inlines(source), [text(source)]);
        assert!(
            diagnostics[0].message.starts_with("{pep} "),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_an_entity_role_may_have_a_name_rst_cannot_write() {
        // Given
        let schema = load_schema("[[role]]\nname = \"a__b\"", &NoReservedNames).unwrap();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let ctx = ctx.with_schema(&schema);

        // When
        let document = parse("a.md", "{a__b}`c`", &ctx).document;

        // Then
        let [rinx_ast::Node::Paragraph { content, .. }] = document.nodes.as_slice() else {
            panic!("a paragraph: {:?}", document.nodes);
        };
        assert!(
            matches!(
                content.as_slice(),
                [InlineNode::EntityReference { role, .. }] if role == "a__b"
            ),
            "{content:?}"
        );
    }

    #[test]
    fn test_a_bare_role_is_one_of_the_default_domain() {
        // Given
        let source = "{macro}`M`";

        // When
        let in_c = parse("a.md", source, &ParseCtx::with_domain(Domain::C)).document;
        let in_py = parse("a.md", source, &ParseCtx::with_domain(Domain::Py)).document;

        // Then
        assert_eq!(in_c.diagnostics, []);
        assert_eq!(in_py.diagnostics.len(), 1);
    }

    #[test]
    fn test_an_ignored_role_shows_its_text_and_is_recorded() {
        // Given
        let config = load_parser_config("ignored_roles = [\"gh\"]").unwrap();
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        let output = parse("a.md", "a {gh}`b`", &ctx.with_parser_config(&config));

        // Then
        assert_eq!(output.document.nodes.len(), 1);
        assert_eq!(output.document.diagnostics, []);
        let ignored = &output.source_map.ignored_roles;
        assert_eq!(ignored.len(), 1, "{ignored:?}");
    }

    #[test]
    fn test_a_role_records_its_name_and_target() {
        // Given / When / Then
        assert_eq!(
            tokens("> é {ref}``b\n> c <d>`` {sub}`e`"),
            [
                (TokenKind::Role, (1, 5), (1, 10)),
                (TokenKind::Reference, (2, 6), (2, 7)),
                (TokenKind::Role, (2, 11), (2, 16)),
            ]
        );
        assert_eq!(
            tokens("~~~{rubric} {doc}`/a`\n~~~"),
            [
                (TokenKind::Directive, (1, 4), (1, 12)),
                (TokenKind::Role, (1, 13), (1, 18)),
                (TokenKind::Reference, (1, 19), (1, 21)),
            ]
        );
    }
}
