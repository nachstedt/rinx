//! Lists: with bullets, numbered, of tasks and of definitions.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, Checkbox, DefinitionListItem, Enumerator, EnumeratorFormat, Node,
};
use rinx_markdown::{DefinedTerm, DefinitionList, Delimiter, List, ListItem, ListKind};

use super::blocks::Lowering;
use crate::context::ParseCtx;
use crate::parser_config::Checkboxes;

impl Lowering<'_, '_> {
    /// A list. A tight one looks like a loose one, as with Sphinx, whose page
    /// has a `<p>` in each item of either.
    pub(super) fn list(&mut self, list: &List, ctx: &ParseCtx<'_>) -> Node {
        let items = list
            .items
            .iter()
            .map(|item| self.list_item(item, ctx))
            .collect();
        match list.kind {
            ListKind::Bullet(bullet) => Node::BulletList {
                bullet: bullet.as_char(),
                items,
                classes: Vec::new(),
            },
            ListKind::Ordered { start, delimiter } => Node::EnumeratedList {
                start: numbered_from(start, delimiter),
                items,
                classes: Vec::new(),
            },
        }
    }

    /// One item of a list.
    fn list_item(&mut self, item: &ListItem, ctx: &ParseCtx<'_>) -> rinx_ast::ListItem {
        let checkbox = item.task.map(|task| Checkbox {
            is_checked: task.is_done,
            is_enabled: ctx.myst_config().checkboxes == Checkboxes::Enabled,
        });
        let nodes = self.contained(&item.blocks, item.lines.end, ctx);
        let extent = self.lines.extent(item.marker.start(), item.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::Region, extent);
        rinx_ast::ListItem {
            checkbox,
            nodes,
            block: ctx.record_block_lines(extent),
        }
    }

    /// A list of definitions, with the classes MyST-Parser gives it.
    pub(super) fn definition_list(&mut self, list: &DefinitionList, ctx: &ParseCtx<'_>) -> Node {
        let items = list.items.iter();
        Node::DefinitionList {
            items: items.map(|item| self.defined_term(item, ctx)).collect(),
            classes: ["simple", "myst"].map(str::to_string).to_vec(),
        }
    }

    /// A term with its definitions, of which the grammar gives at least one.
    fn defined_term(&mut self, item: &DefinedTerm, ctx: &ParseCtx<'_>) -> DefinitionListItem {
        let term = self.prose(&item.term, ctx);
        let mut definitions = Vec::with_capacity(item.definitions.len());
        for definition in &item.definitions {
            definitions.push(self.contained(&definition.blocks, definition.lines.end, ctx));
        }
        let extent = item
            .term
            .lines()
            .first()
            .zip(item.definitions.last())
            .map(|(line, last)| self.lines.extent(line.slice.start(), last.lines.end, ctx));
        let mut definitions = definitions.into_iter();
        DefinitionListItem {
            term,
            definition: definitions.next().unwrap_or_default(),
            further_definitions: definitions.collect(),
            block: extent.and_then(|extent| ctx.record_block_lines(extent)),
        }
    }
}

/// The enumerator of a list counting from `start`.
fn numbered_from(start: u32, delimiter: Delimiter) -> Enumerator {
    let format = match delimiter {
        Delimiter::Period => EnumeratorFormat::Period,
        Delimiter::Parenthesis => EnumeratorFormat::RightParen,
    };
    Enumerator::arabic(format, start)
}

#[cfg(test)]
mod tests {
    use rinx_ast::InlineNode;

    use super::*;
    use crate::myst::test_support::{extended, extended_reported, markdown, parse_with, text};
    use crate::unplaced;

    #[test]
    fn test_numbered_from_keeps_the_delimiter() {
        // Given / When
        let markers = [Delimiter::Period, Delimiter::Parenthesis]
            .map(|delimiter| numbered_from(7, delimiter).to_string());

        // Then
        assert_eq!(markers, ["7.", "7)"]);
    }

    #[test]
    fn test_a_task_has_its_checkbox_where_the_extension_is_on() {
        // Given
        let source = "- [ ] a\n- [x] b\n- c\n";
        let boxes = |nodes: &[Node]| match nodes {
            [Node::BulletList { items, .. }] => {
                let items = items.iter();
                items
                    .map(|item| item.checkbox.map(|it| (it.is_checked, it.is_enabled)))
                    .collect::<Vec<_>>()
            }
            nodes => panic!("a list: {nodes:?}"),
        };
        let enabled = "enable_extensions = [\"tasklist\"]\nenable_checkboxes = true\n";

        // When
        let shown = extended(source);
        let editable = parse_with(enabled, source).document.nodes;
        let plain = markdown(source);

        // Then
        assert_eq!(
            boxes(&shown),
            [Some((false, false)), Some((true, false)), None]
        );
        assert_eq!(
            boxes(&editable),
            [Some((false, true)), Some((true, true)), None]
        );
        assert_eq!(boxes(&plain), [None, None, None]);
        let Node::BulletList { items, .. } = &shown[0] else {
            panic!("a list");
        };
        assert_eq!(items[0].nodes, [Node::paragraph(vec![text("a")])]);
    }

    #[test]
    fn test_a_term_has_all_its_definitions() {
        // Given / When
        let nodes = extended("*a* b\n: c\n: d\n\n  - e\n\nf\n: g\n");

        // Then
        let [Node::DefinitionList { items, classes }] = &nodes[..] else {
            panic!("a list: {nodes:?}");
        };
        assert_eq!(classes, &["simple", "myst"]);
        let paragraph = |it| Node::paragraph(vec![text(it)]);
        assert_eq!(
            items[0].term,
            [InlineNode::Emphasis(vec![text("a")]), text(" b")]
        );
        assert_eq!(items[0].definition, [paragraph("c")]);
        assert_eq!(items[0].further_definitions.len(), 1);
        assert_eq!(items[0].further_definitions[0][0], paragraph("d"));
        assert_eq!(items[1].definition, [paragraph("g")]);
        assert_eq!(items[1].further_definitions, Vec::<Vec<Node>>::new());
    }

    #[test]
    fn test_what_a_term_and_its_definitions_hold_is_reported_in_place() {
        // Given / When
        let reported = extended_reported("{x}`a`\n: b\n: ```{y}\n  ```\n\n- [ ] {z}`c`\n");

        // Then
        assert_eq!(
            reported,
            [
                ("directive.unknown", 3, 3),
                ("interpreted.unknown-role", 1, 1),
                ("interpreted.unknown-role", 6, 7),
            ]
        );
    }

    #[test]
    fn test_a_term_is_placed_with_its_definitions() {
        // Given
        let parsed = parse_with(
            "enable_extensions = [\"deflist\"]\n",
            "a\n\nt\n: b\n: c\n  d\n\ne\n",
        );

        // When
        let Node::DefinitionList { items, .. } = &parsed.document.nodes[1] else {
            panic!("a list");
        };
        let block = items[0].block.expect("a place");
        let lines = parsed.source_map.block_lines(block).expect("its lines");

        // Then
        assert_eq!((lines.start.line, lines.end.line), (3, 6));
        assert_ne!(unplaced(&parsed.document), parsed.document);
    }
}
