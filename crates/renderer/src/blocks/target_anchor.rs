//! The anchor of a label (`.. _name:`) written in a document.
//!
//! docutils' `PropagateTargets` moves the ids of an internal target written
//! directly before an element onto that element, so the target writes nothing
//! itself. rinx keeps writing a target's `<a id>` before the element — the
//! counterpart of the empty `<span id>` docutils' HTML writer adds for an
//! element's further ids — except where a section carries that very id: a
//! label `.. _Sec:` before the section `Sec`, whose own id is `sec`.

use std::fmt::Write as _;

use rinx_ast::TargetName;

use crate::RenderCtx;

/// Renders the label `name`: its `<a id>`, unless the page already holds the
/// name — from an earlier definition of it — or the section below carries
/// the id ([`rinx_ast::DocumentAnchors::is_on_section`]).
///
/// The name is claimed either way, so a later definition of it writes no
/// anchor either.
pub(crate) fn render_target_anchor(html: &mut String, name: &TargetName, ctx: &mut RenderCtx<'_>) {
    if let Some(id) = ctx.claim_target_id(Some(name))
        && !ctx.anchors.is_on_section(name)
    {
        let escaped = html_escape::encode_double_quoted_attribute(id);
        let _ = writeln!(html, "<a id=\"{escaped}\"></a>");
    }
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
