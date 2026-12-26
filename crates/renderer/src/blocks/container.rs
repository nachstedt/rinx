//! A fence of colons that names no directive: blocks in a `<div>`.

use std::fmt::Write as _;

use rinx_ast::Node;

use crate::RenderCtx;

/// Renders `body` in a `<div>` with `classes` and the `docutils` that docutils'
/// own writer adds last.
pub(super) fn render_container(
    html: &mut String,
    classes: &[String],
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let classes = classes.iter().map(String::as_str).chain(["docutils"]);
    let classes: Vec<&str> = classes.collect();
    let classes = classes.join(" ");
    let classes = html_escape::encode_double_quoted_attribute(&classes);
    let _ = writeln!(html, "<div class=\"{classes}\">");
    super::render_nodes(html, body, ctx);
    let _ = writeln!(html, "</div>");
}

#[cfg(test)]
mod tests {
    use rinx_ast::{Directive, InlineNode};
    use rinx_index::ProjectIndex;

    use super::*;
    use crate::blocks::render_test_support::render_directive_html;

    #[test]
    fn test_render_container_escapes_its_classes_and_renders_its_blocks() {
        // Given
        let text = InlineNode::Text("a".to_string());
        for (classes, expected) in [
            (vec![], "docutils"),
            (vec!["b\"c".to_string()], "b&quot;c docutils"),
        ] {
            let container = Directive::Container {
                classes,
                body: vec![Node::paragraph(vec![text.clone()])],
            };

            // When
            let html = render_directive_html(&container, &ProjectIndex::default(), "index");

            // Then
            assert_eq!(
                html.trim_end(),
                format!("<div class=\"{expected}\">\n<p>a</p>\n</div>")
            );
        }
    }
}
