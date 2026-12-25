//! `.. rubric::` rendering: docutils' `<p class="rubric">`, or the heading
//! `:heading-level:` asks for, as Sphinx writes it.

use std::fmt::Write as _;

use rinx_ast::{Named, Rubric, RubricLevel};

use super::target_anchor::render_slug_anchor;
use crate::RenderCtx;
use crate::inline::render_inlines;

/// Renders a `.. rubric::`.
pub(super) fn render_rubric(html: &mut String, rubric: &Rubric, ctx: &mut RenderCtx<'_>) {
    render_slug_anchor(html, rubric.slug.as_ref(), ctx);
    let tag = rubric
        .heading_level
        .map_or_else(|| "p".to_string(), heading_tag);
    let mut classes = rubric.classes.clone();
    classes.push("rubric".to_string());
    let _ = write!(
        html,
        "<{tag} class=\"{}\"",
        html_escape::encode_double_quoted_attribute(&classes.join(" "))
    );
    let id = ctx
        .claim_target_id(rubric.name.as_ref().map(Named::value))
        .or_else(|| ctx.claim_rubric_id(rubric));
    if let Some(id) = id {
        let _ = write!(
            html,
            " id=\"{}\"",
            html_escape::encode_double_quoted_attribute(id)
        );
    }
    html.push('>');
    render_inlines(html, &rubric.title, ctx);
    let _ = writeln!(html, "</{tag}>");
}

/// The element of a heading at `level`.
fn heading_tag(level: RubricLevel) -> String {
    format!("h{}", level.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::render_test_support::render_directive_html;
    use rinx_ast::{Directive, InlineNode};
    use rinx_index::ProjectIndex;

    fn rubric() -> Rubric {
        Rubric {
            title: vec![
                InlineNode::Text("Pears & ".to_string()),
                InlineNode::Strong(vec![InlineNode::Text("apples".to_string())]),
            ],
            heading_level: None,
            classes: Vec::new(),
            name: None,
            implicit_name: None,
            slug: None,
            span: None,
        }
    }

    fn html_of(rubric: Rubric) -> String {
        render_directive_html(
            &Directive::Rubric(Box::new(rubric)),
            &ProjectIndex::default(),
            "test.rst",
        )
    }

    #[test]
    fn test_a_rubric_is_a_paragraph_of_its_own_class() {
        // Given / When
        let html = html_of(rubric());

        // Then
        assert_eq!(
            html,
            "<p class=\"rubric\">Pears &amp; <strong>apples</strong></p>\n"
        );
    }

    #[test]
    fn test_a_heading_in_a_quote_carries_an_id_once_on_the_page() {
        // Given
        let source = "> # *What*'s new\n\n(what-s-new)=\n- # !\n\n```{rubric} What's new\n```\n";
        let ctx = rinx_parser::ParseCtx::default();
        let doc = rinx_parser::parse("a.md", source, &ctx).document;

        // When
        let html = crate::render(&doc, &ProjectIndex::default(), "a.md").html;

        // Then
        let ids: Vec<&str> = html.split(" id=\"").skip(1).collect();
        let ids: Vec<&str> = ids.iter().filter_map(|id| id.split('"').next()).collect();
        assert_eq!(ids, ["what-s-new", "what-s-new-1", "rubric-1"], "{html}");
        assert!(
            html.contains("<p class=\"rubric\" id=\"what-s-new\">"),
            "{html}"
        );
        assert!(html.contains("<p class=\"rubric\">What"), "{html}");
    }

    #[test]
    fn test_a_heading_level_makes_it_that_heading() {
        // Given
        let rubric = Rubric {
            heading_level: Some(RubricLevel::Four),
            classes: vec!["wide".to_string()],
            ..rubric()
        };

        // When
        let html = html_of(rubric);

        // Then
        assert_eq!(
            html,
            "<h4 class=\"wide rubric\">Pears &amp; <strong>apples</strong></h4>\n"
        );
    }

    #[test]
    fn test_heading_tag_names_the_html_element() {
        // Given / When / Then
        assert_eq!(heading_tag(RubricLevel::One), "h1");
        assert_eq!(heading_tag(RubricLevel::Six), "h6");
    }
}
