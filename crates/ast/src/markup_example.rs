//! The `.. markup-example::` node: one piece of markup in reStructuredText and
//! in Markdown, with what both render to.
//!
//! The directive is rinx's own. See `docs/decisions/055-markup-example.md`.

use serde::{Deserialize, Serialize};

use crate::code_block::CodeBlock;
use crate::inline_node::InlineNode;
use crate::named::Named;
use crate::node::Node;
use crate::span::Span;
use crate::target_name::TargetName;

/// One piece of markup in both formats, shown as written and as rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkupExample {
    /// The reStructuredText as written. It has neither a caption nor a name:
    /// those are the whole example's.
    pub rst: CodeBlock,
    /// The Markdown as written, likewise.
    pub myst: CodeBlock,
    /// The argument: the caption above both sources.
    pub caption: Option<Vec<InlineNode>>,
    /// `:output-prefix:` — the text between the sources and the result; `None`
    /// when the option was not written.
    pub output_prefix: Option<Vec<InlineNode>>,
    /// `:class:` — classes of the container around everything.
    pub classes: Vec<String>,
    /// `:name:` — makes the whole example a `:ref:` target.
    pub name: Option<Named<TargetName>>,
    /// The content of [`Self::rst`] parsed, which that of [`Self::myst`] is
    /// checked to equal; `None` with `:no-result:`.
    pub body: Option<Vec<Node>>,
    /// Where the directive was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Child, CodeBlockSource, CodeLanguage, Directive, EnumerableKind, enumerable_elements,
        explicit_targets, for_each_child, for_each_inline_list, inline_plain_text,
    };

    fn text(text: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(text.to_string())]
    }

    fn source(language: &str) -> CodeBlock {
        CodeBlock {
            source: CodeBlockSource::CodeBlock,
            language: CodeLanguage::parse(language),
            content: "Body.".to_string(),
            caption: None,
            name: None,
            classes: Vec::new(),
            linenos: false,
            lineno_start: None,
            emphasize_lines: Vec::new(),
            force: false,
            span: None,
        }
    }

    /// An example with a caption, a prefix, a name and `body`.
    fn example(body: Option<Vec<Node>>) -> Node {
        Node::directive(Directive::MarkupExample(Box::new(MarkupExample {
            rst: source("rst"),
            myst: source("markdown"),
            caption: Some(text("Caption")),
            output_prefix: Some(text("Prefix")),
            classes: Vec::new(),
            name: Some(TargetName::new("example").into()),
            body,
            span: None,
        })))
    }

    fn children(example: &Node) -> Vec<String> {
        let mut children = Vec::new();
        for_each_child(example, &mut |child| {
            children.push(match child {
                Child::Inline(inlines) => inline_plain_text(inlines),
                Child::Nodes(nodes) => format!("{} nodes", nodes.len()),
            });
        });
        children
    }

    #[test]
    fn test_its_children_are_the_caption_the_prefix_and_the_body() {
        // Given
        let with_result = example(Some(vec![Node::paragraph(text("Body."))]));
        let without = example(None);

        // When / Then
        assert_eq!(children(&with_result), ["Caption", "Prefix", "1 nodes"]);
        assert_eq!(children(&without), ["Caption", "Prefix"]);
    }

    #[test]
    fn test_its_inline_lists_reach_into_the_body() {
        // Given
        let nodes = [example(Some(vec![Node::paragraph(text("Body."))]))];

        // When
        let mut texts = Vec::new();
        for_each_inline_list(&nodes, &mut |inlines| {
            texts.push(inline_plain_text(inlines));
        });

        // Then
        assert_eq!(texts, ["Caption", "Prefix", "Body."]);
    }

    #[test]
    fn test_it_is_one_numbered_code_block_and_one_target() {
        // Given
        let nodes = [example(None)];

        // When
        let elements = enumerable_elements(&nodes);
        let targets = explicit_targets(&nodes);

        // Then
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].kind, EnumerableKind::CodeBlock);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, TargetName::new("example"));
    }
}
