//! `glossary` directive rendering and the bare `.. index::` anchor.

use std::fmt::Write as _;

use crate::RenderCtx;
use crate::inline::render_inlines;

/// Renders a `glossary` directive as a definition list (`<dl>`), in the order
/// of the terms when `sorted`.
///
/// The parser keeps the written order, by which anonymous references are
/// paired with their targets.
pub(super) fn render_glossary(
    html: &mut String,
    entries: &[rinx_ast::GlossaryEntry],
    sorted: bool,
    ctx: &mut RenderCtx<'_>,
) {
    let mut entries: Vec<_> = entries.iter().collect();
    if sorted {
        entries.sort_by_cached_key(|entry| entry.sort_key());
    }
    let _ = writeln!(html, "<dl class=\"glossary\">");
    for entry in entries {
        for term in &entry.terms {
            if let Some(id) = ctx.claim_term_id(&term.name) {
                let id_attr = html_escape::encode_double_quoted_attribute(id);
                let _ = write!(html, "  <dt id=\"{id_attr}\">");
            } else {
                let _ = write!(html, "  <dt>");
            }
            render_inlines(html, &term.text, ctx);
            let _ = writeln!(html, "</dt>");
        }
        let _ = write!(html, "  <dd>");
        super::render_nodes(html, &entry.definition, ctx);
        let _ = writeln!(html, "</dd>");
    }
    let _ = writeln!(html, "</dl>");
}

/// Renders a `.. index::` directive as a bare, invisible anchor at its
/// document position — like `Node::Comment`, it produces no visible content;
/// the genindex page links here via `id`.
pub(super) fn render_index_anchor(html: &mut String, id: &str) {
    let id_attr = html_escape::encode_double_quoted_attribute(id);
    let _ = writeln!(html, "<span id=\"{id_attr}\"></span>");
}

#[cfg(test)]
mod tests {
    use crate::test_support::names_mut;
    use rinx_ast::{Directive, Document, InlineNode, Node, TermName};
    use rinx_index::{ProjectIndex, TermLocation};

    fn render_doc(doc: &Document) -> String {
        let index = ProjectIndex::default();
        crate::render(doc, &index, &doc.path).html
    }

    #[test]
    fn test_render_index_directive_produces_invisible_anchor() {
        // Given
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::directive(Directive::Index {
                entries: vec![rinx_ast::IndexEntry::Term {
                    primary: "execution".to_string(),
                    subentry: None,
                    main: false,
                }],
                id: "index-0".to_string(),
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then — a bare anchor, no other visible content
        assert_eq!(result, "<span id=\"index-0\"></span>\n");
    }
    #[test]
    fn test_render_glossary_single_entry() {
        // Given
        let doc = Document::new(
            "glossary.rst".to_string(),
            vec![Node::directive(Directive::Glossary {
                entries: vec![rinx_ast::GlossaryEntry {
                    terms: vec![rinx_ast::GlossaryTerm::unplaced("environment")],
                    definition: vec![Node::paragraph(vec![InlineNode::Text(
                        "A structure.".to_string(),
                    )])],
                }],
                sorted: false,
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("<dl class=\"glossary\">"));
        assert!(result.contains("<dt id=\"term-environment\">environment</dt>"));
        assert!(result.contains("<dd>"));
        assert!(result.contains("A structure."));
        assert!(result.contains("</dl>"));
    }
    #[test]
    fn test_render_glossary_multi_term_entry_produces_multiple_dt() {
        // Given
        let doc = Document::new(
            "glossary.rst".to_string(),
            vec![Node::directive(Directive::Glossary {
                entries: vec![rinx_ast::GlossaryEntry {
                    terms: vec![
                        rinx_ast::GlossaryTerm::unplaced("term 1"),
                        rinx_ast::GlossaryTerm::unplaced("term 2"),
                    ],
                    definition: vec![Node::paragraph(vec![InlineNode::Text(
                        "Shared.".to_string(),
                    )])],
                }],
                sorted: false,
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("<dt id=\"term-term-1\">term 1</dt>"));
        assert!(result.contains("<dt id=\"term-term-2\">term 2</dt>"));
        assert_eq!(result.matches("<dd>").count(), 1);
    }
    #[test]
    fn test_render_glossary_sorts_the_entries_only_when_asked() {
        // Given
        let entries: Vec<rinx_ast::GlossaryEntry> = ["b", "Ab", "aa"]
            .map(|name| rinx_ast::GlossaryEntry {
                terms: vec![rinx_ast::GlossaryTerm::unplaced(name)],
                definition: vec![],
            })
            .into();
        let order = |sorted| {
            let directive = Directive::Glossary {
                entries: entries.clone(),
                sorted,
            };
            let doc = Document::new("g.rst".to_string(), vec![Node::directive(directive)]);
            let html = render_doc(&doc);
            let mut names = ["b", "Ab", "aa"];
            names.sort_by_key(|name| html.find(&format!(">{name}</dt>")).unwrap());
            names
        };

        // When / Then
        assert_eq!(order(false), ["b", "Ab", "aa"]);
        assert_eq!(order(true), ["aa", "Ab", "b"]);
    }
    #[test]
    fn test_render_glossary_escapes_html_in_terms() {
        // Given
        let doc = Document::new(
            "glossary.rst".to_string(),
            vec![Node::directive(Directive::Glossary {
                entries: vec![rinx_ast::GlossaryEntry {
                    terms: vec![rinx_ast::GlossaryTerm::unplaced("a < b")],
                    definition: vec![],
                }],
                sorted: false,
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("a &lt; b"));
        assert!(!result.contains("a < b"));
    }
    #[test]
    fn test_render_term_reference_resolved_links_to_glossary_doc() {
        // Given
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::TermReference {
                display: "environment".to_string(),
                term: "environment".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );

        // When
        let result = crate::render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("href=\"glossary.html#term-environment\""));
        assert!(result.contains("class=\"xref std std-term\""));
        assert!(result.contains(">environment<"));
    }
    #[test]
    fn test_render_term_reference_with_custom_display_text() {
        // Given
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::TermReference {
                display: "the env".to_string(),
                term: "environment".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );

        // When
        let result = crate::render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("href=\"glossary.html#term-environment\""));
        assert!(result.contains(">the env<"));
    }
    #[test]
    fn test_render_term_reference_broken_link_when_term_not_found() {
        // Given
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::TermReference {
                display: "unknown".to_string(),
                term: "unknown".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let index = ProjectIndex::default(); // empty — no glossary terms

        // When
        let result = crate::render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("class=\"broken-link\""));
        assert!(result.contains(">unknown<"));
    }
    #[test]
    fn test_render_term_reference_computes_relative_path_across_directories() {
        // Given — document is in a subdirectory, glossary is at root
        let doc = Document::new(
            "guide/page.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::TermReference {
                display: "foo".to_string(),
                term: "foo".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("foo"),
            TermLocation::new("glossary.rst", "term-foo"),
        );

        // When
        let result = crate::render(&doc, &index, &doc.path).html;

        // Then — href should traverse up one directory
        assert!(result.contains("href=\"../glossary.html#term-foo\""));
    }
}
