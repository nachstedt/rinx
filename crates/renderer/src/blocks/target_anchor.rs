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

use rinx_ast::{Node, TargetName};

use crate::RenderCtx;

/// Renders the label `name`: its `<a id>`, unless the page already holds the
/// name — from an earlier definition of it — or it needs none of its
/// own ([`rinx_ast::DocumentAnchors::needs_anchor`]).
///
/// The name is claimed either way, so a later definition of it writes no
/// anchor either.
pub(crate) fn render_target_anchor(html: &mut String, name: &TargetName, ctx: &mut RenderCtx<'_>) {
    if let Some(id) = ctx.claim_target_id(Some(name))
        && ctx.anchors.needs_anchor(name)
    {
        write_anchor(html, id);
    }
}

/// Renders the internal anonymous target `target` as the `<a id>` the
/// reference paired with it links — once, though an entity's template may
/// show the section holding it twice.
pub(crate) fn render_anonymous_target_anchor(
    html: &mut String,
    target: &Node,
    ctx: &mut RenderCtx<'_>,
) {
    if let Some(id) = ctx.anonymous_links.take_anchor_of(target) {
        write_anchor(html, &id);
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
    fn test_render_target_anchor_escapes_a_quote_in_the_name() {
        // Given / When
        let html = page(".. _the \"best\" way:\n\nText.\n");

        // Then
        assert_eq!(
            html,
            "<a id=\"the &quot;best&quot; way\"></a>\n<p>Text.</p>\n"
        );
    }
}
