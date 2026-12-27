//! The anchor of an internal target — a label (`.. _name:`) or an anonymous
//! one (`.. __:`) — written in a document.
//!
//! docutils' `PropagateTargets` moves the ids of an internal target written
//! directly before an element onto that element, so the target writes nothing
//! itself. rinx keeps writing a target's `<a id>` before the element — the
//! counterpart of the empty `<span id>` docutils' HTML writer adds for an
//! element's further ids — except where a section carries that very id: a
//! label `.. _Sec:` before the section `Sec`, whose own id is `sec`. A target
//! chained to one with a destination leads there, so it writes nothing either.

use std::fmt::Write as _;

use rinx_ast::{HeadingSlug, Node, TargetName};

use crate::RenderCtx;

/// Renders the target `node`. One that leads elsewhere writes nothing.
pub(super) fn render_target(html: &mut String, node: &Node, ctx: &mut RenderCtx<'_>) {
    match node {
        Node::Target {
            name,
            destination: None,
            ..
        } => render_target_anchor(html, name.value(), ctx),
        Node::AnonymousTarget {
            destination: None, ..
        } => render_anonymous_target_anchor(html, node, ctx),
        _ => {}
    }
}

/// Renders the label `name`: its `<a id>`, unless the page already holds the
/// name — from an earlier definition of it — or it needs none of its
/// own ([`rinx_ast::DocumentAnchors::needs_anchor`]).
///
/// The name is claimed either way, so a later definition of it writes no
/// anchor either.
fn render_target_anchor(html: &mut String, name: &TargetName, ctx: &mut RenderCtx<'_>) {
    if let Some(id) = ctx.claim_target_id(Some(name))
        && ctx.anchors.needs_anchor(name)
    {
        write_anchor(html, id);
    }
}

/// Renders the internal anonymous target `target` as the `<a id>` the
/// reference paired with it links — once, though an entity's template may
/// show the section holding it twice.
fn render_anonymous_target_anchor(html: &mut String, target: &Node, ctx: &mut RenderCtx<'_>) {
    if let Some(id) = ctx.anonymous_links.take_anchor_of(target) {
        write_anchor(html, &id);
    }
}

/// Renders the slug of a heading as the `<a id>` an address from elsewhere may
/// end in, unless the heading carries it itself or an element of the page has
/// that id.
pub(crate) fn render_slug_anchor(
    html: &mut String,
    slug: Option<&HeadingSlug>,
    ctx: &mut RenderCtx<'_>,
) {
    if let Some(slug) = slug
        && ctx.anchors.slug_needs_anchor(slug)
        && ctx.claim_anchor_id(slug.as_str())
    {
        write_anchor(html, slug.as_str());
    }
}

/// Writes an empty element carrying `id`.
fn write_anchor(html: &mut String, id: &str) {
    let escaped = html_escape::encode_double_quoted_attribute(id);
    let _ = writeln!(html, "<a id=\"{escaped}\"></a>");
}

#[cfg(test)]
mod tests {
    use rinx_index::ProjectIndex;

    /// The page `source` renders as, with an empty index.
    fn page(source: &str) -> String {
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;
        crate::render(&doc, &ProjectIndex::default(), &doc.path).html
    }

    #[test]
    fn test_render_target_anchor_writes_an_anchor_before_another_heading() {
        // Given / When
        let html = page(".. _intro:\n\nSec\n---\n");

        // Then
        assert_eq!(html, "<a id=\"intro\"></a>\n<h1 id=\"sec\">Sec</h1>\n");
    }

    #[test]
    fn test_render_target_anchor_leaves_the_id_to_the_heading_carrying_it() {
        // Given / When — written again below, where it writes nothing either.
        let html = page(".. _sec:\n\nSec\n---\n\n.. _sec:\n");

        // Then
        assert_eq!(html, "<h1 id=\"sec\">Sec</h1>\n");
    }

    #[test]
    fn test_render_target_anchor_writes_the_id_a_taken_name_was_given() {
        // Given / When
        let html = page("Sec\n---\n\n.. _sec:\n\nText.\n");

        // Then
        assert_eq!(
            html,
            "<h1 id=\"sec\">Sec</h1>\n<a id=\"sec-1\"></a>\n<p>Text.</p>\n"
        );
    }

    #[test]
    fn test_render_anonymous_target_anchor_is_what_its_reference_links() {
        // Given / When — paired by order, the long form and the short one
        let html = page("a__ b__\n\n.. __:\n\nOne.\n\n__\n\nTwo.\n");

        // Then
        assert_eq!(
            html,
            "<p><a href=\"#target-1\">a</a> <a href=\"#target-2\">b</a></p>\n\
             <a id=\"target-1\"></a>\n<p>One.</p>\n\
             <a id=\"target-2\"></a>\n<p>Two.</p>\n"
        );
    }

    #[test]
    fn test_render_anonymous_target_anchor_avoids_an_id_the_page_holds() {
        // Given / When
        let html = page("a__\n\n.. __:\n\nTarget 1\n--------\n");

        // Then
        assert_eq!(
            html,
            "<p><a href=\"#target-2\">a</a></p>\n\
             <a id=\"target-2\"></a>\n<h1 id=\"target-1\">Target 1</h1>\n"
        );
    }

    #[test]
    fn test_no_anchor_is_written_for_targets_chained_to_a_destination() {
        // Given / When — both kinds, above a URL and above an alias
        let html = page(
            "a_ b_ `x`__ `y`__\n\n.. _a:\n.. __:\n.. _url: https://a.example\n\n\
             .. _b:\n.. __:\n.. _alias: Sec_\n\nSec\n---\n",
        );

        // Then
        assert_eq!(
            html,
            "<p><a href=\"https://a.example\">a</a> <a href=\"#sec\">b</a> \
             <a href=\"https://a.example\">x</a> <a href=\"#sec\">y</a></p>\n\
             <h1 id=\"sec\">Sec</h1>\n"
        );
    }

    /// The page the Markdown `source` renders as, whose headings down to the
    /// third level have slugs, `more` being in the same configuration.
    fn markdown_page(source: &str, more: &str) -> String {
        let config = format!("[myst]\nheading_anchors = 3\n{more}");
        let config = rinx_parser::load_parser_config(&config).expect("a configuration");
        let ctx = rinx_parser::ParseCtx::default().with_parser_config(&config);
        let doc = rinx_parser::parse("page.md", source, &ctx).document;
        crate::render(&doc, &ProjectIndex::default(), &doc.path).html
    }

    #[test]
    fn test_render_slug_anchor_is_written_where_no_element_has_the_id() {
        // Given
        let source = "# A b\n\n## 2.0\n\n> ## 2.0\n\n(a_c)=\n\n## a_c\n\n#### 4.0\n";

        // When / Then
        assert_eq!(
            markdown_page(source, ""),
            "<h1 id=\"a-b\">A b</h1>\n\
             <a id=\"20\"></a>\n<h2 id=\"section-1\">2.0</h2>\n\
             <blockquote>\n<a id=\"20-1\"></a>\n\
             <p class=\"rubric\" id=\"rubric-1\">2.0</p>\n</blockquote>\n\
             <a id=\"a_c\"></a>\n<h2 id=\"a-c\">a_c</h2>\n\
             <h3 id=\"section-2\">4.0</h3>\n"
        );
    }

    #[test]
    fn test_render_slug_anchor_is_left_out_of_a_page_that_is_to_have_none() {
        // Given
        let source = "# 1.0\n\n```{py:function} f()\n## 2.0\n```\n";

        // When
        let html = markdown_page(source, "heading_anchors_html_ids = false\n");

        // Then
        assert!(html.starts_with("<h1 id=\"section-1\">1.0</h1>"), "{html}");
        assert!(!html.contains("<a id="), "{html}");
        assert!(html.contains("<h2 id=\"section-2\">2.0</h2>"), "{html}");
    }

    #[test]
    fn test_write_anchor_escapes_the_id() {
        // Given
        let mut html = String::new();

        // When
        super::write_anchor(&mut html, "a\"b");

        // Then
        assert_eq!(html, "<a id=\"a&quot;b\"></a>\n");
    }

    #[test]
    fn test_render_target_anchor_spells_the_name_as_an_id() {
        // Given / When
        let html = page(".. _the \"best\" way:\n\nText.\n");

        // Then
        assert_eq!(html, "<a id=\"the-best-way\"></a>\n<p>Text.</p>\n");
    }
}
