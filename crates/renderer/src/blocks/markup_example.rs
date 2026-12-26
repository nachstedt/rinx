//! `.. markup-example::` rendering: both sources in tabs, then what they render
//! to.
//!
//! The container and the result are those of `.. rst-example::`. The tabs are
//! sphinx-design's `.. tab-set::`, class for class, which switches them by
//! style sheet alone:
//!
//! ```html
//! <div class="results markup-example docutils container">
//!   <div class="sd-tab-set docutils" role="radiogroup" aria-label="Format of the source">
//!     <input type="radio" name="sd-tab-set-1" id="sd-tab-item-1" checked="checked">
//!     <label class="sd-tab-label" for="sd-tab-item-1" data-sync-group="markup" data-sync-id="rst">…</label>
//!     <div class="sd-tab-content docutils">…the source, as a code block…</div>
//!     …the same for Markdown…
//!   </div>
//!   <div class="results-prefix docutils container">…</div>
//!   <div class="result docutils container">…the result…</div>
//! </div>
//! ```
//!
//! `assets/tabs.js` chooses the same `data-sync-id` in all sets of a
//! `data-sync-group`. The page loads it only if [`RenderCtx::synced_tab_sets`]
//! counts a set.
//!
//! The set has a name for screen readers, as sphinx-design's has not. It is the
//! only element around both radio buttons, so the group holds the sources too, as
//! a `<fieldset>` would: an element around the buttons alone would part them from
//! the content that the style sheet shows beside them.

use std::fmt::Write as _;

use rinx_ast::MarkupExample;

use crate::RenderCtx;

use super::code_block::{render_caption, render_code_block_directive};
use super::rst_example::{open_example, render_result};

/// What the tabs of all examples have in common, by which `assets/tabs.js`
/// switches them together.
const SYNC_GROUP: &str = "markup";

/// What a screen reader calls the choice between the tabs.
const GROUP_NAME: &str = "Format of the source";

/// Renders a `.. markup-example::`, whose caption has the `numfig` number
/// `number`.
pub(super) fn render_markup_example(
    html: &mut String,
    example: &MarkupExample,
    number: Option<&str>,
    ctx: &mut RenderCtx<'_>,
) {
    open_example(
        html,
        &example.classes,
        Some("markup-example"),
        example.name.as_ref(),
        ctx,
    );
    render_caption(html, example.caption.as_deref(), number, ctx);

    ctx.synced_tab_sets += 1;
    // Radio buttons of one name exclude each other over the whole page.
    let set = ctx.id_allocator.allocate_numbered("sd-tab-set");
    let _ = writeln!(
        html,
        "<div class=\"sd-tab-set docutils\" role=\"radiogroup\" aria-label=\"{GROUP_NAME}\">"
    );
    for (label, sync_id, source, checked) in [
        (
            "reStructuredText",
            "rst",
            &example.rst,
            " checked=\"checked\"",
        ),
        ("Markdown", "myst", &example.myst, ""),
    ] {
        let id = ctx.id_allocator.allocate_numbered("sd-tab-item");
        let _ = writeln!(
            html,
            "<input type=\"radio\" name=\"{set}\" id=\"{id}\"{checked}>"
        );
        let _ = writeln!(
            html,
            "<label class=\"sd-tab-label\" for=\"{id}\" data-sync-group=\"{SYNC_GROUP}\" \
             data-sync-id=\"{sync_id}\">{label}</label>"
        );
        let _ = writeln!(html, "<div class=\"sd-tab-content docutils\">");
        render_code_block_directive(html, source, None, ctx);
        let _ = writeln!(html, "</div>");
    }
    let _ = writeln!(html, "</div>");

    if let Some(body) = &example.body {
        render_result(html, example.output_prefix.as_deref(), body, ctx);
    }
    let _ = writeln!(html, "</div>");
}

#[cfg(test)]
mod tests {
    use rinx_ast::{
        CodeBlock, CodeBlockSource, CodeLanguage, Directive, InlineNode, MarkupExample, Node,
        TargetName,
    };
    use rinx_index::ProjectIndex;

    use crate::blocks::render_test_support::render_directive_html;

    fn text(text: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(text.to_string())]
    }

    fn source(content: &str) -> CodeBlock {
        CodeBlock {
            source: CodeBlockSource::CodeBlock,
            language: CodeLanguage::parse("text"),
            content: content.to_string(),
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

    fn example() -> MarkupExample {
        MarkupExample {
            rst: source("a < b"),
            myst: source("a > b"),
            caption: None,
            output_prefix: None,
            classes: Vec::new(),
            name: None,
            body: Some(vec![Node::paragraph(text("The result."))]),
            span: None,
        }
    }

    fn html_of(directive: &Directive) -> String {
        render_directive_html(directive, &ProjectIndex::default(), "test.rst")
    }

    fn html_of_example(example: MarkupExample) -> String {
        html_of(&Directive::MarkupExample(Box::new(example)))
    }

    #[test]
    fn test_the_sets_of_tabs_on_a_page_are_counted() {
        // Given
        let example = || Node::directive(Directive::MarkupExample(Box::new(example())));
        let sets = |nodes| {
            let document = rinx_ast::Document::new("a.rst".to_string(), nodes);
            crate::render(&document, &ProjectIndex::default(), "a.rst").synced_tab_sets
        };

        // When / Then
        assert_eq!(sets(vec![Node::paragraph(text("No tabs."))]), 0);
        assert_eq!(sets(vec![example(), example()]), 2);
    }

    #[test]
    fn test_the_sources_are_tabs_above_one_result() {
        // Given / When
        let html = html_of_example(example());

        // Then
        assert!(html.starts_with("<div class=\"results markup-example docutils container\">\n<div class=\"sd-tab-set docutils\" role=\"radiogroup\" aria-label=\"Format of the source\">\n<input type=\"radio\" name=\"sd-tab-set-1\" id=\"sd-tab-item-1\" checked=\"checked\">\n<label class=\"sd-tab-label\" for=\"sd-tab-item-1\" data-sync-group=\"markup\" data-sync-id=\"rst\">reStructuredText</label>\n<div class=\"sd-tab-content docutils\">\n"), "{html}");
        assert!(html.contains("<input type=\"radio\" name=\"sd-tab-set-1\" id=\"sd-tab-item-2\">\n<label class=\"sd-tab-label\" for=\"sd-tab-item-2\" data-sync-group=\"markup\" data-sync-id=\"myst\">Markdown</label>"), "{html}");
        let places = ["a &lt; b", "a &gt; b", "class=\"result docutils"].map(|it| html.find(it));
        assert!(places.is_sorted() && places[0].is_some(), "{html}");
        assert_eq!(html.matches("The result.").count(), 1);
        assert!(!html.contains("results-prefix"), "{html}");
    }

    #[test]
    fn test_the_caption_the_prefix_the_classes_and_the_name_are_there_once() {
        // Given
        let example = MarkupExample {
            caption: Some(text("A comparison")),
            output_prefix: Some(text("Gives:")),
            classes: vec!["wide".to_string()],
            name: Some(TargetName::new("both").into()),
            ..example()
        };

        // When
        let html = html_of_example(example);

        // Then
        assert!(html.contains("<div class=\"wide results markup-example docutils container\""));
        for once in [
            "<span class=\"caption-text\">A comparison</span>",
            "<div class=\"results-prefix docutils container\">Gives:</div>",
            " id=\"both\"",
        ] {
            assert_eq!(html.matches(once).count(), 1, "{once} in {html}");
        }
    }

    #[test]
    fn test_without_a_result_there_are_the_sources_alone() {
        // Given / When
        let html = html_of_example(MarkupExample {
            body: None,
            output_prefix: Some(text("Gives:")),
            ..example()
        });

        // Then
        assert!(html.contains("a &gt; b"));
        assert!(
            !html.contains("Gives:") && !html.contains("class=\"result "),
            "{html}"
        );
    }

    #[test]
    fn test_two_examples_have_tabs_of_their_own() {
        // Given
        let one = Node::directive(Directive::MarkupExample(Box::new(example())));

        // When
        let html = html_of(&Directive::Container {
            classes: Vec::new(),
            body: vec![one.clone(), one],
        });

        // Then
        for once in [
            "id=\"sd-tab-item-1\"",
            "id=\"sd-tab-item-4\"",
            "name=\"sd-tab-set-2\" id=\"sd-tab-item-3\" checked",
        ] {
            assert_eq!(html.matches(once).count(), 1, "{once} in {html}");
        }
    }
}
