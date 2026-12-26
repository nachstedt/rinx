//! The `.. rst-example::` node: markup shown as its source and as what it
//! renders to.
//!
//! The directive is sphinx-immaterial's, as is `.. myst-example::` for
//! Markdown; `.. rest-example::` is sphinx-toolbox's name for the first. See
//! `docs/decisions/052-rst-example.md`.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::code_block::CodeBlock;
use crate::inline_node::InlineNode;
use crate::named::Named;
use crate::node::Node;
use crate::source_format::SourceFormat;
use crate::span::Span;
use crate::target_name::TargetName;

/// Which directive wrote an [`RstExample`].
///
/// Says which markup the content is in, and drives one class of the rendered
/// container. All names take the same argument and options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RstExampleSource {
    /// `.. rst-example::` — sphinx-immaterial's name.
    RstExample,
    /// `.. rest-example::` — sphinx-toolbox's name.
    RestExample,
    /// `.. myst-example::` — sphinx-immaterial's name for one in Markdown.
    MystExample,
}

impl RstExampleSource {
    /// The markup the content is written in, whatever that of the document is.
    #[must_use]
    pub const fn format(self) -> SourceFormat {
        match self {
            Self::RstExample | Self::RestExample => SourceFormat::Rst,
            Self::MystExample => SourceFormat::Markdown,
        }
    }
}

/// A directive name that is no spelling of an example.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownRstExampleSource;

impl FromStr for RstExampleSource {
    type Err = UnknownRstExampleSource;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "rst-example" => Ok(Self::RstExample),
            "rest-example" => Ok(Self::RestExample),
            "myst-example" => Ok(Self::MystExample),
            _ => Err(UnknownRstExampleSource),
        }
    }
}

/// One piece of markup, shown as written and as rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RstExample {
    /// Which directive wrote it.
    pub source: RstExampleSource,
    /// The content as written. The directive's argument is its caption, and
    /// it has no name of its own: `:name:` is the whole example's.
    pub code: CodeBlock,
    /// `:output-prefix:` — the text between the source and the result; `None`
    /// when the option was not written.
    pub output_prefix: Option<Vec<InlineNode>>,
    /// `:class:` — classes of the container around both halves.
    pub classes: Vec<String>,
    /// `:name:` — makes the whole example a `:ref:` target.
    pub name: Option<Named<TargetName>>,
    /// The content parsed: what [`Self::code`] renders to.
    pub body: Vec<Node>,
    /// Where the directive was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_block::CodeBlockSource;
    use crate::code_language::CodeLanguage;
    use crate::{Child, Directive, EnumerableKind, enumerable_elements, for_each_child};

    fn text(text: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(text.to_string())]
    }

    /// An example with a caption, a prefix and a name, over one paragraph.
    fn example() -> Node {
        Node::directive(Directive::RstExample(Box::new(RstExample {
            source: RstExampleSource::RstExample,
            code: CodeBlock {
                source: CodeBlockSource::CodeBlock,
                language: CodeLanguage::parse("rst"),
                content: "Body.".to_string(),
                caption: Some(text("Caption")),
                name: None,
                classes: Vec::new(),
                linenos: false,
                lineno_start: None,
                emphasize_lines: Vec::new(),
                force: false,
                span: None,
            },
            output_prefix: Some(text("Prefix")),
            classes: Vec::new(),
            name: Some(TargetName::new("example").into()),
            body: vec![Node::paragraph(text("Body."))],
            span: None,
        })))
    }

    #[test]
    fn test_only_myst_example_holds_markdown() {
        // Given
        let names = ["rst-example", "rest-example", "myst-example"];

        // When
        let formats = names.map(|name| name.parse().map(RstExampleSource::format));

        // Then
        let rst = Ok(SourceFormat::Rst);
        assert_eq!(formats, [rst, rst, Ok(SourceFormat::Markdown)]);
    }

    #[test]
    fn test_its_children_are_the_caption_the_prefix_and_the_body() {
        // Given
        let example = example();

        // When
        let mut children = Vec::new();
        for_each_child(&example, &mut |child| {
            children.push(match child {
                Child::Inline(inlines) => crate::inline_plain_text(inlines),
                Child::Nodes(nodes) => format!("{} nodes", nodes.len()),
            });
        });

        // Then
        assert_eq!(children, ["Caption", "Prefix", "1 nodes"]);
    }

    #[test]
    fn test_a_captioned_example_is_numbered_as_a_code_block() {
        // Given
        let nodes = [example()];

        // When
        let elements = enumerable_elements(&nodes);

        // Then
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].kind, EnumerableKind::CodeBlock);
    }

    #[test]
    fn test_each_name_is_a_source() {
        // Given / When / Then
        assert_eq!("rst-example".parse(), Ok(RstExampleSource::RstExample));
        assert_eq!("rest-example".parse(), Ok(RstExampleSource::RestExample));
        assert_eq!(
            "example".parse::<RstExampleSource>(),
            Err(UnknownRstExampleSource)
        );
    }
}
