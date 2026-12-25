//! Headings, and what one becomes where no section may start.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, Diagnostic, DiagnosticCode, Directive, HeadingSlug, InlineNode,
    Node, Rubric, for_each_inline_node_mut, written_name,
};
use rinx_markdown::{Block, HeadingLevel, Inlines, Text};

use super::blocks::Lowering;
use super::slugs::slug_text;
use crate::context::{ParseCtx, SectionTitles};
use crate::inline::titling_nodes;
use crate::section_levels::MarkdownLevel;

impl Lowering<'_, '_> {
    /// The heading at `block`, which is a rubric in a quote or list item. In an
    /// included file it counts as many more `#` as `:heading-offset:` says.
    pub(super) fn heading(
        &mut self,
        block: &Block,
        signs: HeadingLevel,
        text: &Text,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let markup = self.markup(text, ctx);
        let offset = ctx.markdown_inclusion().heading_offset;
        let signs = signs.number().saturating_add(offset);
        let slug = self.slug(signs, &markup, ctx);
        let title = on_one_line(self.lowered(text, markup, ctx));
        if ctx.section_titles() == SectionTitles::Forbidden {
            return self.rubric(block, title, slug, ctx);
        }
        let MarkdownLevel {
            level,
            parent_signs,
        } = self.section_levels.of_markdown(signs);
        if signs > parent_signs + 1 {
            self.diagnostics.push(Diagnostic::at(
                DiagnosticCode::HeadingLevelSkipped,
                skipped_level_message(signs, parent_signs),
                self.lines.rest_of_line(block.start(), ctx),
            ));
        }
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::Heading { level }, extent);
        let (text, name) = titling_nodes(title, ctx);
        // Without the line under the title, where there is one.
        let line = self.lines.rest_of_line(block.start(), ctx);
        Node::Heading {
            level,
            name,
            text,
            slug,
            block: ctx.record_block_lines(line),
            classes: Vec::new(),
        }
    }

    /// The slug of the heading of level `signs` whose text is `markup`, unless
    /// it has none.
    fn slug(&self, signs: u8, markup: &Inlines, ctx: &ParseCtx<'_>) -> Option<HeadingSlug> {
        let config = ctx.myst_config();
        if !config.heading_anchors.covers(signs) {
            return None;
        }
        let slug = config.heading_slug_func.slug(&slug_text(&markup.nodes));
        HeadingSlug::new(
            self.state.number_slug(slug),
            config.heading_anchors_html_ids,
        )
    }

    /// The rubric showing `title`, a heading that starts no section.
    fn rubric(
        &self,
        block: &Block,
        title: Vec<InlineNode>,
        slug: Option<HeadingSlug>,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let (title, name) = titling_nodes(title, ctx);
        Node::directive(Directive::Rubric(Box::new(Rubric {
            implicit_name: Some(written_name(name.as_deref(), &title).into_owned()),
            title,
            slug,
            // MyST-Parser notes the level, but Sphinx writes a `<p>`.
            heading_level: None,
            classes: Vec::new(),
            name: None,
            span: self.lines.rest_of_line(block.start(), ctx),
        })))
    }
}

/// `title` with a space for each line ending in its text. An underlined title may
/// have several lines, but a list of titles has one for each.
fn on_one_line(mut title: Vec<InlineNode>) -> Vec<InlineNode> {
    for_each_inline_node_mut(&mut title, &mut |node| {
        if let InlineNode::Text(text) | InlineNode::RefusedRole { text, .. } = node
            && text.contains('\n')
        {
            *text = text.replace('\n', " ");
        }
    });
    title
}

/// What a heading of level `signs` is reported with that stands directly in
/// the section of one of level `parent_signs`, or in none.
fn skipped_level_message(signs: u8, parent_signs: u8) -> String {
    if parent_signs == 0 {
        format!("a heading of level {signs} is in no section; its own is one at the top")
    } else {
        format!(
            "a heading of level {signs} follows one of level {parent_signs}; \
             its section is directly below that one's"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{markdown, reported};
    use crate::{load_parser_config, parse, parse_document, placed_heading};
    use rinx_ast::{Position, Span, walk_nodes};

    #[test]
    fn test_a_title_of_several_lines_is_on_one() {
        // Given
        let source = "a *b\nc* {d}`e\nf`\ng\n===\n";

        // When
        let nodes = markdown(source);

        // Then
        let [Node::Heading { text, .. }] = nodes.as_slice() else {
            panic!("a heading: {nodes:?}");
        };
        assert_eq!(rinx_ast::inline_plain_text(text), "a b c {d}`e f` g");
    }

    /// The level of each heading of `text`.
    fn levels(text: &str) -> Vec<u8> {
        markdown(text)
            .iter()
            .filter_map(|node| match node {
                Node::Heading { level, .. } => Some(*level),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_a_level_is_how_deep_the_section_lies() {
        // Given / When / Then
        assert_eq!(
            levels("# a\n\n## b\n\n### c\n\n## d\n\ne\n=\n"),
            [1, 2, 3, 2, 1]
        );
        assert_eq!(levels("# a\n\n### b\n\n### c\n\n## d\n"), [1, 2, 2, 2]);
    }

    #[test]
    fn test_a_skipped_level_is_reported_at_the_heading() {
        // Given
        let text = "## a\n\n# b\n\n### c\n";

        // When
        let found = reported(text);

        // Then
        assert_eq!(
            found,
            [
                ("heading.level-skipped", 1, 1),
                ("heading.level-skipped", 5, 1)
            ]
        );
        let messages = [
            "a heading of level 2 is in no section; its own is one at the top",
            "a heading of level 3 follows one of level 1; its section is directly below that one's",
        ];
        let diagnostics = parse_document("a.md", text).diagnostics;
        let written = diagnostics.iter().map(|found| found.message.as_str());
        assert!(written.eq(messages), "{diagnostics:?}");
    }

    #[test]
    fn test_a_title_is_named_by_its_plain_text() {
        // Given — images, raw HTML and line breaks give no name
        let names = |text: &str| match markdown(text).remove(0) {
            Node::Heading { name, .. } => name,
            node => panic!("a heading: {node:?}"),
        };

        // When / Then
        assert_eq!(names("# A `b` [c](https://e.org)\n"), None);
        assert_eq!(names("# ![x](b.png) Project\n").as_deref(), Some("Project"));
        assert_eq!(names("# a -- *b*\n").as_deref(), Some("a -- b"));
        assert_eq!(names("a<br>b\\\nc\n===\n").as_deref(), Some("abc"));
        assert_eq!(names("#\n"), None);
    }

    #[test]
    fn test_a_heading_in_a_container_is_a_rubric_and_not_reported() {
        // Given
        let text = "# a\n\n> ### *b* -- c\n\n## d\n";

        // When
        let nodes = markdown(text);

        // Then
        let Node::BlockQuote { content, .. } = &nodes[1] else {
            panic!("a quote: {nodes:?}");
        };
        let Node::Directive {
            directive: Directive::Rubric(rubric),
            ..
        } = &content[0]
        else {
            panic!("a rubric: {content:?}");
        };
        let expected = [
            InlineNode::Emphasis(vec![InlineNode::Text("b".to_string())]),
            InlineNode::Text(" \u{2013} c".to_string()),
        ];
        assert_eq!(
            (rubric.title.as_slice(), rubric.heading_level),
            (&expected[..], None)
        );
        assert_eq!(reported(text), []);
        assert_eq!(levels(text), [1, 2]);
    }

    /// The slug of each heading and rubric of `text` under the `[myst]` table
    /// `config`.
    fn slugs(text: &str, config: &str) -> Vec<Option<String>> {
        let config = load_parser_config(&format!("[myst]\n{config}")).expect("a configuration");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let document = parse("a.md", text, &ctx).document;
        let mut slugs = Vec::new();
        walk_nodes(&document.nodes, &mut |node| {
            let slug = match node {
                Node::Heading { slug, .. } => slug,
                Node::Directive {
                    directive: Directive::Rubric(rubric),
                    ..
                } => &rubric.slug,
                _ => return,
            };
            slugs.push(slug.as_ref().map(|slug| slug.as_str().to_string()));
        });
        slugs
    }

    #[test]
    fn test_a_heading_has_a_slug_down_to_the_level_set() {
        // Given
        let text = "# It's -- *a* `b`\n\n> ## a\n\n### a\n\n## a\n\n## !\n";
        let some = |slug: &str| Some(slug.to_string());

        // When / Then
        assert_eq!(slugs(text, ""), [None, None, None, None, None]);
        assert_eq!(
            slugs(text, "heading_anchors = 2"),
            [some("its----a-b"), some("a"), None, some("a-1"), None]
        );
        assert_eq!(
            slugs(
                text,
                "heading_anchors = 3\nheading_slug_func = \"docutils\""
            ),
            [some("it-s-a-b"), some("a"), some("a-1"), some("a-2"), None]
        );
    }

    #[test]
    fn test_a_heading_is_placed_at_its_title() {
        // Given
        let (document, map) = crate::parse_placed("a.md", "\n  Two\nlines\n=====\n");

        // When
        let (level, _, line) = placed_heading(&document.nodes[0], &map);

        // Then
        let span = |start: (u32, u32), end: (u32, u32)| {
            Span::new(Position::new(start.0, start.1), Position::new(end.0, end.1))
        };
        assert_eq!((level, line), (1, Some(span((2, 3), (2, 6)))));
        let block = map.syntax.blocks[0];
        assert_eq!(block.kind, SyntaxBlockKind::Heading { level: 1 });
        assert_eq!(block.lines, span((2, 3), (4, 6)));
    }
}
