//! Math between dollar signs: what the directive and the role `math` make of the
//! same LaTeX.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, Directive, InlineNode, Named, Node, TargetName, TokenKind,
    TokenModifier, TokenModifiers,
};
use rinx_markdown::{Block, Environment, InlineMath, MathBlock, Slice, Text, ZeroBasedSpan};

use super::blocks::Lowering;
use super::inlines::InlineText;
use super::places::span;
use crate::context::ParseCtx;
use crate::directives::split_equations;

impl Lowering<'_, '_> {
    /// The equations of `math`, which `block` is.
    pub(super) fn math(&self, block: &Block, math: &MathBlock, ctx: &ParseCtx<'_>) -> Node {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::LiteralBlock, extent);
        let joined = math.content.joined();
        let lines: Vec<String> = joined.split('\n').map(str::to_string).collect();
        let first = first_written(&math.content).map_or(block.start(), |line| line.start());
        Node::directive(Directive::Math {
            parts: split_equations(&lines),
            label: math.label.map(|label| equation_label(label, ctx)),
            name: None,
            nowrap: false,
            is_numbered: false,
            classes: Vec::new(),
            span: self.lines.rest_of_line(first, ctx),
        })
    }

    /// The equation `math`, which `block` is: that of a directive with
    /// `:nowrap:`, but for the number it has without a label. No `\label` in it
    /// is one either, as in MyST-Parser.
    pub(super) fn environment(
        &self,
        block: &Block,
        math: &Environment,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::LiteralBlock, extent);
        Node::directive(Directive::Math {
            parts: vec![math.content.joined().into_owned()],
            label: None,
            name: None,
            nowrap: true,
            is_numbered: math.is_numbered,
            classes: vec!["amsmath".to_string()],
            span: self.lines.rest_of_line(block.start(), ctx),
        })
    }
}

/// The first line of `content` that something stands on, from there on.
fn first_written<'a>(content: &Text<'a>) -> Option<Slice<'a>> {
    let mut lines = content
        .lines()
        .iter()
        .map(|line| line.slice.trimmed_start());
    lines.find(|line| !line.text.is_empty())
}

/// The name of the equation that `label` stands behind. Its whitespace becomes
/// dashes, by which `{eq}` has to call it: that is how MyST-Parser sets up
/// `dollarmath`.
fn equation_label(label: Slice, ctx: &ParseCtx<'_>) -> Named<TargetName> {
    let written = span(label.span(), ctx);
    ctx.record_token(
        TokenKind::Reference,
        TokenModifiers::NONE.with(TokenModifier::Declaration),
        written,
    );
    let name = TargetName::new(&dashed(label.text));
    Named::new(name, ctx.record_name(written))
}

/// `label` with a dash in place of each run of whitespace (`re.sub` of `\s+`).
fn dashed(label: &str) -> String {
    let mut name = String::with_capacity(label.len());
    let mut is_in_space = false;
    for character in label.chars() {
        let is_space = character.is_whitespace() || matches!(character, '\u{1c}'..='\u{1f}');
        if !is_space {
            name.push(character);
        } else if !is_in_space {
            name.push('-');
        }
        is_in_space = is_space;
    }
    name
}

impl InlineText<'_> {
    /// The node of `math`, written at `written`.
    pub(super) fn math(&self, math: &InlineMath, written: ZeroBasedSpan) -> InlineNode {
        InlineNode::Math {
            latex: math.content.clone(),
            display: math.is_display,
            span: self.span(written),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{
        extended, extended_inlines, extended_reported, inlines, markdown, parse_with,
    };
    use crate::unplaced;

    /// The settings that math between dollar signs is read with.
    const DOLLARS: &str = "enable_extensions = [\"dollarmath\"]\n";

    /// The equations and the label of `node`.
    fn equations(node: &Node) -> (Vec<&str>, Option<&str>) {
        let Node::Directive {
            directive: Directive::Math { parts, label, .. },
            ..
        } = node
        else {
            panic!("math: {node:?}");
        };
        let label = label.as_ref().map(|label| label.value().as_str());
        (parts.iter().map(String::as_str).collect(), label)
    }

    /// Forgets where the equations of `node` are written.
    fn unplace(node: &mut Node) {
        if let Node::Directive {
            directive: Directive::Math { span, .. },
            ..
        } = node
        {
            *span = None;
        }
    }

    #[test]
    fn test_math_is_what_the_directive_makes_of_it() {
        // Given
        let pairs = [
            ("$$\na\n$$", "```{math}\na\n```"),
            ("$$\na\n\nb \\\\\nc\n$$", "```{math}\na\n\nb \\\\\nc\n```"),
            ("$$\na\n$$ (b)", "```{math}\n:label: b\na\n```"),
            ("$$$$", "```{math}\n```"),
        ];

        for (dollars, directive) in pairs {
            // When / Then
            let [dollars, directive] = [extended(dollars), markdown(directive)].map(|nodes| {
                let mut directive = nodes[0].clone();
                unplace(&mut directive);
                directive
            });
            assert_eq!(dollars, directive);
        }
    }

    #[test]
    fn test_a_label_has_dashes_for_its_spaces() {
        // Given
        let nodes = extended("$$a$$ (My  eq)\n\n$$ b\n\n c $$");

        // When / Then
        assert_eq!(equations(&nodes[0]), (vec!["a"], Some("my-eq")));
        assert_eq!(equations(&nodes[1]), (vec![" b", " c "], None));
        let names = ["a b", " a", "a \u{a0}\tb ", "a", "a\u{1c}\u{1f}b"].map(dashed);
        assert_eq!(names, ["a-b", "-a", "a-b-", "a", "a-b"]);
    }

    #[test]
    fn test_first_written_skips_blank_lines() {
        // Given
        let first = |text| first_written(&Text::of(text)).map(|line| (line.line, line.column));

        // When / Then
        assert_eq!(first(" \n\n  a\nb"), Some((2, 2)));
        assert_eq!(first(" \n"), None);
    }

    #[test]
    fn test_math_is_placed_at_its_first_line_and_its_label() {
        // Given
        let source = "> $$\n>\n>  x\n> $$ (é b)\n";

        // When
        let parsed = parse_with(DOLLARS, source);

        // Then
        let Node::BlockQuote { content, .. } = &parsed.document.nodes[0] else {
            panic!("a quote: {:?}", parsed.document.nodes);
        };
        let Node::Directive {
            directive: Directive::Math { label, span, .. },
            block,
        } = &content[0]
        else {
            panic!("math: {content:?}");
        };
        let place = |span: rinx_ast::Span| (span.start.line, span.start.column, span.end.column);
        assert_eq!(span.map(place), Some((3, 4, 5)));
        assert!(block.is_some());
        let map = &parsed.source_map;
        let name = label.as_ref().and_then(Named::id).expect("a placed name");
        assert_eq!(map.name_span(name).map(place), Some((4, 7, 10)));
        let folded = map.syntax.blocks.iter().any(|block| {
            block.kind == SyntaxBlockKind::LiteralBlock
                && (block.lines.start.line, block.lines.end.line) == (1, 4)
        });
        assert!(folded, "{:?}", map.syntax.blocks);
        let declared = TokenModifiers::NONE.with(TokenModifier::Declaration);
        assert!(
            map.syntax
                .tokens
                .iter()
                .any(|token| { place(token.span) == (4, 7, 10) && token.modifiers == declared })
        );
    }

    #[test]
    fn test_math_within_a_text_is_what_the_role_makes_of_it() {
        // Given
        let dollars = "*a* $\\alpha\\ <b>$ # $c$";
        let roles = "*a* {math}`\\alpha\\ <b>` # {math}`c`";

        // When / Then
        assert_eq!(extended_inlines(dollars), inlines(roles));
        assert!(extended_reported("$'a' -- b...$ $$ $").is_empty());
    }

    #[test]
    fn test_math_between_two_dollars_is_shown_on_its_own() {
        // Given
        let settings = format!("{DOLLARS}dmath_double_inline = true\n");

        // When
        let nodes = unplaced(&parse_with(&settings, "a $$b$$").document).nodes;

        // Then
        let Node::Paragraph { content, .. } = &nodes[0] else {
            panic!("a paragraph: {nodes:?}");
        };
        let InlineNode::Math { latex, display, .. } = &content[1] else {
            panic!("math: {content:?}");
        };
        assert_eq!((latex.as_str(), *display), ("b", true));
    }

    #[test]
    fn test_an_environment_is_what_the_directive_makes_of_it_without_wrapping() {
        // Given
        let latex = "\\begin{align*}\na &= b\n\n  c\n\\end{align*}";
        let directive = format!("```{{math}}\n:nowrap:\n:class: amsmath\n{latex}\n```");

        // When
        let [environment, directive] = [extended(latex), markdown(&directive)].map(|nodes| {
            let mut node = nodes[0].clone();
            unplace(&mut node);
            node
        });

        // Then
        assert_eq!(environment, directive);
    }

    #[test]
    fn test_an_environment_without_a_star_has_a_number_and_no_label() {
        // Given
        let source = "- a\n\n  \\begin{gather}\n  é \\label{b}\n  \\end{gather}  \n";

        // When
        let parsed = parse_with("enable_extensions = [\"amsmath\"]\n", source);

        // Then
        let Node::BulletList { items, .. } = &parsed.document.nodes[0] else {
            panic!("a list: {:?}", parsed.document.nodes);
        };
        let Node::Directive {
            directive:
                Directive::Math {
                    parts,
                    label: None,
                    name: None,
                    nowrap: true,
                    is_numbered: true,
                    classes,
                    span: Some(span),
                },
            block: Some(_),
        } = &items[0].nodes[1]
        else {
            panic!("a numbered equation: {items:?}");
        };
        assert_eq!(
            parts[..],
            ["\\begin{gather}\né \\label{b}\n\\end{gather}  "]
        );
        assert_eq!(classes[..], ["amsmath"]);
        let place = (span.start.line, span.start.column, span.end.column);
        assert_eq!(place, (3, 3, 17));
    }

    #[test]
    fn test_dollar_signs_are_text_without_the_extension() {
        // Given
        let nodes = markdown("$a$\n\n$$\nb\n$$ (c)\n");

        // When / Then
        let is_text =
            |node: &Node| matches!(node, Node::Paragraph { content, .. } if content.len() == 1);
        assert_eq!(nodes.len(), 2);
        assert!(nodes.iter().all(is_text), "{nodes:?}");
    }
}
