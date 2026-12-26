//! `.. rst-example::` and `.. myst-example::` rendering: the source, then what it renders to.
//!
//! The element is sphinx-immaterial's, class for class, so a site styled for
//! it keeps its appearance:
//!
//! ```html
//! <div class="results docutils container">
//!   …the source, as a code block…
//!   <div class="results-prefix docutils container">…</div>
//!   <div class="result docutils container">…the result…</div>
//! </div>
//! ```
//!
//! `.. rest-example::` adds the class sphinx-toolbox gives its container.

use std::fmt::Write as _;

use rinx_ast::{Named, RstExample, RstExampleSource};

use crate::RenderCtx;
use crate::inline::render_inlines;

use super::code_block::render_code_block_directive;
use super::dispatch::render_nodes;

/// Renders a `.. rst-example::`, whose source block's caption has the
/// `numfig` number `number`.
pub(super) fn render_rst_example(
    html: &mut String,
    example: &RstExample,
    number: Option<&str>,
    ctx: &mut RenderCtx<'_>,
) {
    let mut classes = example.classes.clone();
    classes.push("results".to_string());
    if example.source == RstExampleSource::RestExample {
        classes.push("rest-example".to_string());
    }
    let classes = classes.join(" ");
    let _ = write!(
        html,
        "<div class=\"{} docutils container\"",
        html_escape::encode_double_quoted_attribute(&classes)
    );
    if let Some(id) = ctx.claim_target_id(example.name.as_ref().map(Named::value)) {
        let _ = write!(
            html,
            " id=\"{}\"",
            html_escape::encode_double_quoted_attribute(id)
        );
    }
    let _ = writeln!(html, ">");
    render_code_block_directive(html, &example.code, number, ctx);
    if let Some(prefix) = &example.output_prefix {
        html.push_str("<div class=\"results-prefix docutils container\">");
        render_inlines(html, prefix, ctx);
        let _ = writeln!(html, "</div>");
    }
    let _ = writeln!(html, "<div class=\"result docutils container\">");
    render_nodes(html, &example.body, ctx);
    let _ = writeln!(html, "</div>");
    let _ = writeln!(html, "</div>");
}

#[cfg(test)]
mod tests {
    use rinx_ast::{
        CodeBlock, CodeBlockSource, CodeLanguage, Directive, InlineNode, Node, RstExample,
        RstExampleSource,
    };

    use rinx_index::ProjectIndex;

    use crate::blocks::render_test_support::render_directive_html;

    fn text(text: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(text.to_string())]
    }

    fn example() -> RstExample {
        RstExample {
            source: RstExampleSource::RstExample,
            code: CodeBlock {
                source: CodeBlockSource::CodeBlock,
                language: CodeLanguage::parse("text"),
                content: "a < b".to_string(),
                caption: None,
                name: None,
                classes: Vec::new(),
                linenos: false,
                lineno_start: None,
                emphasize_lines: Vec::new(),
                force: false,
                span: None,
            },
            output_prefix: None,
            classes: Vec::new(),
            name: None,
            body: vec![Node::paragraph(text("The result."))],
            span: None,
        }
    }

    fn html_of(example: RstExample) -> String {
        render_directive_html(
            &Directive::RstExample(Box::new(example)),
            &ProjectIndex::default(),
            "test.rst",
        )
    }

    #[test]
    fn test_the_source_comes_before_the_result() {
        // Given / When
        let html = html_of(example());

        // Then
        let source = html.find("a &lt; b").expect("the source");
        let result = html
            .find("<div class=\"result docutils container\">\n<p>The result.</p>")
            .expect("the result");
        assert!(source < result, "{html}");
        assert!(html.contains("<div class=\"results docutils container\">"));
        assert!(!html.contains("results-prefix"), "{html}");
        assert!(!html.contains("rest-example"), "{html}");
    }

    #[test]
    fn test_the_prefix_and_caption_are_shown() {
        // Given
        let mut example = example();
        example.output_prefix = Some(text("Gives:"));
        example.code.caption = Some(text("A comparison"));

        // When
        let html = html_of(example);

        // Then
        assert!(html.contains("<div class=\"results-prefix docutils container\">Gives:</div>"));
        assert!(html.contains("<span class=\"caption-text\">A comparison</span>"));
    }

    #[test]
    fn test_the_container_has_the_written_classes_and_its_directive_s() {
        // Given
        let example = RstExample {
            source: RstExampleSource::RestExample,
            classes: vec!["wide".to_string()],
            ..example()
        };

        // When
        let html = html_of(example);

        // Then
        assert!(html.contains("<div class=\"wide results rest-example docutils container\">"));
    }
}
