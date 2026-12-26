use crate::blocks::written_extent;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::indent::{indent_width, strip_indent};
use crate::section_levels::SectionLevels;
use rinx_ast::{Diagnostic, DiagnosticCode, Node};

use super::indented_block::{IndentedBlock, report_missing_blank_line};

/// Detects whether `line` opens a bullet-list item, returning the bullet, the
/// item's indent, and the column its text starts at — `None` when the bullet
/// stands alone on its line.
pub(super) fn detect_bullet_item(line: &str) -> Option<(char, usize, Option<usize>)> {
    let item_indent = indent_width(line);
    let mut rest = strip_indent(line, item_indent).chars();
    let bullet = rest
        .next()
        .filter(|c| matches!(c, '*' | '+' | '-' | '•' | '‣' | '⁃'))?;
    let after_bullet = rest.as_str();
    if after_bullet.trim().is_empty() {
        return Some((bullet, item_indent, None));
    }
    let gap = indent_width(after_bullet);
    (gap > 0).then_some((bullet, item_indent, Some(item_indent + 1 + gap)))
}

pub(super) fn try_parse_bullet_list(
    lines: &[&str],
    start_i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let mut items = Vec::new();
    let mut i = start_i;
    let mut current_bullet = None;
    let mut list_indent = 0;
    // Whether a different bullet ended the list, which `ListBulletChanged`
    // reports in its own words.
    let mut ended_by_bullet_change = false;

    while i < lines.len() {
        let line = lines[i].trim_end();

        if line.trim().is_empty() {
            break;
        }

        if let Some((bullet, item_indent, text_column)) = detect_bullet_item(line) {
            match current_bullet {
                None => {
                    current_bullet = Some(bullet);
                    list_indent = item_indent;
                }
                Some(cur_bullet) => {
                    if item_indent != list_indent {
                        break;
                    } else if bullet != cur_bullet {
                        if i > 0 && !lines[i - 1].trim().is_empty() {
                            diagnostics.push(Diagnostic::at(
                                DiagnosticCode::ListBulletChanged,
                                format!(
                                    "Different bullet characters in adjacent lists ('{cur_bullet}' and '{bullet}'). A blank line is required to separate lists.",
                                ),
                                ctx.line_span(i, line),
                            ));
                        }
                        ended_by_bullet_change = true;
                        break;
                    }
                }
            }

            let body = match text_column {
                Some(column) => IndentedBlock::aligned_with(lines, i, column),
                None => IndentedBlock::after_marker(lines, i, item_indent, None),
            };
            items.push(rinx_ast::ListItem {
                checkbox: None,
                nodes: body.parse(section_levels, diagnostics, ctx),
                block: ctx.record_block_lines(written_extent(lines, i, body.end - i, ctx)),
            });
            i = body.end;
        } else {
            break;
        }
    }

    if items.is_empty() {
        return None;
    }
    if !ended_by_bullet_change {
        report_missing_blank_line(
            DiagnosticCode::ListBulletNoBlankLine,
            "Bullet list",
            lines,
            i,
            diagnostics,
            ctx,
        );
    }
    Some((
        i - start_i,
        Node::BulletList {
            bullet: current_bullet.unwrap(),
            items,
            classes: Vec::new(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::InlineNode;

    #[test]
    fn test_parse_bullet_list_simple() {
        let input = "* Item 1\n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { bullet, items, .. } = &doc.nodes[0] {
            assert_eq!(*bullet, '*');
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].nodes.len(), 1);
            if let Node::Paragraph {
                content: inlines, ..
            } = &items[0].nodes[0]
            {
                assert_eq!(inlines[0], InlineNode::Text("Item 1".to_string()));
            }
        } else {
            panic!("Expected BulletList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_bullet_list_nested() {
        let input = "* Item 1\n\n  * Subitem 1\n\n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { bullet, items, .. } = &doc.nodes[0] {
            assert_eq!(*bullet, '*');
            assert_eq!(items.len(), 2);
            // Item 1 should have 2 nodes: Paragraph "Item 1" and BulletList
            assert_eq!(items[0].nodes.len(), 2);
            assert!(matches!(items[0].nodes[1], Node::BulletList { .. }));
        } else {
            panic!("Expected BulletList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_bullet_list_paragraph_continuation() {
        let input = "* Item 1\n  * Subitem 1\n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { bullet, items, .. } = &doc.nodes[0] {
            assert_eq!(*bullet, '*');
            assert_eq!(items.len(), 2);
            // Item 1 should have 1 node: Paragraph "Item 1\n* Subitem 1"
            assert_eq!(items[0].nodes.len(), 1);
            if let Node::Paragraph {
                content: inlines, ..
            } = &items[0].nodes[0]
            {
                assert_eq!(
                    inlines[0],
                    InlineNode::Text("Item 1\n* Subitem 1".to_string())
                );
            } else {
                panic!("Expected Paragraph, got {:?}", items[0].nodes[0]);
            }
        } else {
            panic!("Expected BulletList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_bullet_list_diagnostic_adjacent_different_bullets() {
        let input = "* Item 1\n- Item 2";
        let doc = parse_document("test.rst", input);
        // Should be 2 lists because of different bullets
        assert_eq!(doc.nodes.len(), 2);
        assert!(!doc.diagnostics.is_empty());
        assert!(
            doc.diagnostics[0]
                .message
                .contains("Different bullet characters in adjacent lists")
        );
    }

    #[test]
    fn test_parse_bullet_list_multi_line_item() {
        let input = "* Item 1 line 1\n  Item 1 line 2\n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            if let Node::Paragraph {
                content: inlines, ..
            } = &items[0].nodes[0]
            {
                assert_eq!(
                    inlines[0],
                    InlineNode::Text("Item 1 line 1\nItem 1 line 2".to_string())
                );
            }
        }
    }

    #[test]
    fn test_parse_bullet_list_multi_paragraph_item() {
        let input = "* Item 1 Para 1\n\n  Item 1 Para 2\n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].nodes.len(), 2);
            assert!(matches!(items[0].nodes[0], Node::Paragraph { .. }));
            assert!(matches!(items[0].nodes[1], Node::Paragraph { .. }));
        }
    }

    #[test]
    fn test_parse_bullet_list_different_bullets_same_indent() {
        let input = "* Item 1\n+ Item 2\n- Item 3";
        let doc = parse_document("test.rst", input);
        // Different bullets should result in separate lists
        assert_eq!(doc.nodes.len(), 3);
        for node in &doc.nodes {
            assert!(matches!(node, Node::BulletList { .. }));
        }
    }

    #[test]
    fn test_parse_bullet_list_empty_item() {
        let input = "* \n* Item 2";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            assert!(items[0].nodes.is_empty());
        }
    }

    #[test]
    fn test_parse_bullet_list_complex_nesting() {
        let input =
            "* Level 1\n\n  * Level 2\n\n    * Level 3\n\n  * Level 2 again\n\n* Level 1 again";
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1);
        if let Node::BulletList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            // First item Level 1 has a Paragraph and a BulletList
            assert_eq!(items[0].nodes.len(), 2);
            if let Node::BulletList {
                items: l2_items, ..
            } = &items[0].nodes[1]
            {
                assert_eq!(l2_items.len(), 2);
                assert_eq!(l2_items[0].nodes.len(), 2); // Paragraph and Level 3 BulletList
            }
        }
    }

    /// The codes of every diagnostic parsing `input` reports, in order.
    fn diagnostic_codes(input: &str) -> Vec<DiagnosticCode> {
        parse_document("test.rst", input)
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn test_diagnostic_codes_lists_every_reported_code() {
        // Given / When / Then
        assert_eq!(
            diagnostic_codes("* Item 1\n- Item 2"),
            [DiagnosticCode::ListBulletChanged]
        );
    }

    #[test]
    fn test_parse_bullet_list_warns_when_an_unindent_ends_it_without_a_blank_line() {
        // Given
        let input = "- a\n- b\nParagraph.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — reported on the list's last line, as docutils words it
        assert_eq!(doc.diagnostics.len(), 1);
        let diagnostic = &doc.diagnostics[0];
        assert_eq!(diagnostic.code, DiagnosticCode::ListBulletNoBlankLine);
        assert_eq!(
            diagnostic.message,
            "Bullet list ends without a blank line; unexpected unindent."
        );
        assert_eq!(diagnostic.span.map(|span| span.start.line), Some(2));
    }

    #[test]
    fn test_parse_bullet_list_warns_when_an_underline_ends_it() {
        // Given / When / Then
        assert_eq!(
            diagnostic_codes("- Title\n=======\n\nNext."),
            [DiagnosticCode::ListBulletNoBlankLine]
        );
    }

    #[test]
    fn test_parse_bullet_list_does_not_warn_when_a_blank_line_ends_it() {
        // Given / When / Then
        assert_eq!(diagnostic_codes("- a\n- b\n\nParagraph."), []);
    }

    #[test]
    fn test_parse_bullet_list_does_not_warn_at_the_end_of_input() {
        // Given / When / Then
        assert_eq!(diagnostic_codes("- a\n- b"), []);
    }

    #[test]
    fn test_parse_bullet_list_reports_a_changed_bullet_only_once() {
        // Given — the changed bullet is what ends the list, and is reported
        // as that
        // When / Then
        assert_eq!(
            diagnostic_codes("* Item 1\n- Item 2\n\nNext."),
            [DiagnosticCode::ListBulletChanged]
        );
    }
}
