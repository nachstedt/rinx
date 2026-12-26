use crate::blocks::written_extent;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::indent::indent_width;
use crate::inline::{SourceMap, parse_inline_text_mapped};
use crate::section_levels::SectionLevels;
use rinx_ast::{DefinitionListItem, DiagnosticCode, Node};

use super::block_marker::{ends_definition_list, is_never_a_term};
use super::field_marker::split_field_marker;
use super::indented_block::{IndentedBlock, report_missing_blank_line};

/// Detects whether `lines[i]` is the term of a definition-list entry: a
/// non-blank line immediately followed (no blank line in between) by a
/// non-blank line that is *more indented* than it, unless it opens a block
/// of another kind ([`is_never_a_term`]).
///
/// Returns the term's indent on a match.
pub(super) fn detect_definition_term(lines: &[&str], i: usize) -> Option<usize> {
    let line = lines[i].trim_end();
    if line.trim().is_empty() || is_never_a_term(line) {
        return None;
    }
    let term_indent = indent_width(line);

    let next_line = *lines.get(i + 1)?;
    let next_line = next_line.trim_end();
    if next_line.trim().is_empty() {
        return None;
    }
    (indent_width(next_line) > term_indent).then_some(term_indent)
}

/// Parses the definition list starting at `start_i`, if one does.
///
/// Every term after the first is held to a stricter rule, as in docutils: a
/// line that so much as looks like another block's marker ends the list, and
/// is then read afresh ([`ends_definition_list`]).
///
/// Field lists are not supported, so consecutive fields with an indented body
/// are shown as a definition list, which keeps each body apart. It never
/// shares a list with real terms: docutils ends either kind at the other. A
/// field below it with no body to show is no end of the field list, though.
pub(super) fn try_parse_definition_list(
    lines: &[&str],
    start_i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let mut items = Vec::new();
    let mut i = start_i;
    let mut list_indent = None;
    let is_field = |line: &str| split_field_marker(line).is_some();
    let holds_fields = is_field(lines[start_i]);

    while i < lines.len() {
        let line = lines[i].trim_end();

        if line.trim().is_empty() {
            break;
        }
        if !items.is_empty() && (ends_definition_list(line) || is_field(line) != holds_fields) {
            break;
        }

        let Some(term_indent) = detect_definition_term(lines, i) else {
            break;
        };

        match list_indent {
            None => list_indent = Some(term_indent),
            Some(indent) if indent == term_indent => {}
            Some(_) => break,
        }

        // A term is always exactly one line, so its map needs no accumulation.
        let term = parse_inline_text_mapped(
            line.trim(),
            ctx.default_domain,
            &SourceMap::single_line(line.trim(), i, term_indent),
            ctx,
        );
        let definition = IndentedBlock::starting_at(lines, i + 1, term_indent);
        items.push(DefinitionListItem {
            further_definitions: Vec::new(),
            term,
            definition: definition.parse(section_levels, diagnostics, ctx),
            // From the term's line, as an editor reads the entry.
            block: ctx.record_block_lines(written_extent(lines, i, definition.end - i, ctx)),
        });
        i = definition.end;
    }

    if items.is_empty() {
        return None;
    }
    if !(holds_fields && lines.get(i).is_some_and(|line| is_field(line))) {
        let (code, construct) = if holds_fields {
            (DiagnosticCode::ListFieldNoBlankLine, "Field list")
        } else {
            (DiagnosticCode::ListDefinitionNoBlankLine, "Definition list")
        };
        report_missing_blank_line(code, construct, lines, i, diagnostics, ctx);
    }
    let list = Node::DefinitionList {
        items,
        classes: Vec::new(),
    };
    Some((i - start_i, list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::InlineNode;

    #[test]
    fn test_parse_definition_list_single_item() {
        // Given a single term followed by an indented definition
        let input = "Term\n   Definition text.";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then it produces a DefinitionList with one item
        assert_eq!(doc.nodes.len(), 1);
        if let Node::DefinitionList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].term, vec![InlineNode::Text("Term".to_string())]);
            assert_eq!(items[0].definition.len(), 1);
            if let Node::Paragraph {
                content: inlines, ..
            } = &items[0].definition[0]
            {
                assert_eq!(inlines[0], InlineNode::Text("Definition text.".to_string()));
            } else {
                panic!("Expected Paragraph, got {:?}", items[0].definition[0]);
            }
        } else {
            panic!("Expected DefinitionList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_definition_list_multiple_items() {
        // Given two term/definition entries separated by a blank line
        let input = "Term1\n   Def1\n\nTerm2\n   Def2";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then both items are captured in one DefinitionList
        assert_eq!(doc.nodes.len(), 1);
        if let Node::DefinitionList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].term, vec![InlineNode::Text("Term1".to_string())]);
            assert_eq!(items[1].term, vec![InlineNode::Text("Term2".to_string())]);
        } else {
            panic!("Expected DefinitionList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_definition_list_term_with_inline_markup() {
        // Given the CPython benchmark's seealso-style definition list, with
        // :mod:/:ref: roles in the term text
        let input = "Module :mod:`curses.ascii`\n   Utilities for ASCII characters.\n\n:ref:`curses-howto`\n   Tutorial material.";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then the domain-object/ref roles in the term are resolved as inline nodes
        assert_eq!(doc.nodes.len(), 1);
        if let Node::DefinitionList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 2);
            assert!(matches!(
                items[0].term[1],
                InlineNode::DomainObjectReference { .. }
            ));
            assert!(matches!(items[1].term[0], InlineNode::Reference { .. }));
        } else {
            panic!("Expected DefinitionList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_definition_list_does_not_fire_on_plain_paragraph() {
        // Given two lines at the same indentation (no term/definition indent step)
        let input = "Line one\nLine two";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then it stays a single ordinary Paragraph, not a DefinitionList
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &doc.nodes[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text("Line one\nLine two".to_string())
            );
        } else {
            panic!("Expected Paragraph, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_definition_list_multi_paragraph_definition() {
        // Given a definition body containing two paragraphs
        let input = "Term\n   Para 1\n\n   Para 2";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then the single item's definition holds both paragraphs
        if let Node::DefinitionList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].definition.len(), 2);
            assert!(matches!(items[0].definition[0], Node::Paragraph { .. }));
            assert!(matches!(items[0].definition[1], Node::Paragraph { .. }));
        } else {
            panic!("Expected DefinitionList, got {:?}", doc.nodes[0]);
        }
    }

    #[test]
    fn test_parse_definition_list_ends_before_trailing_paragraph() {
        // Given a definition list followed by an unrelated, unindented paragraph
        let input = "Term\n   Def1\n\nNot part of the list";

        // When parsed
        let doc = parse_document("test.rst", input);

        // Then the list ends after its one item and the trailing text is a
        // separate Paragraph node
        assert_eq!(doc.nodes.len(), 2);
        if let Node::DefinitionList { items, .. } = &doc.nodes[0] {
            assert_eq!(items.len(), 1);
        } else {
            panic!("Expected DefinitionList, got {:?}", doc.nodes[0]);
        }
        assert!(matches!(doc.nodes[1], Node::Paragraph { .. }));
    }

    #[test]
    fn test_detect_definition_term_reads_the_term_indent() {
        // Given / When / Then
        assert_eq!(detect_definition_term(&["Term", "   Def"], 0), Some(0));
    }

    #[test]
    fn test_detect_definition_term_rejects_a_line_without_an_indented_one_below() {
        // Given / When / Then
        assert_eq!(detect_definition_term(&["Term"], 0), None);
        assert_eq!(detect_definition_term(&["Term", "", "   Def"], 0), None);
        assert_eq!(detect_definition_term(&["Term", "Text"], 0), None);
    }

    #[test]
    fn test_detect_definition_term_rejects_a_line_opening_another_block() {
        // Given / When / Then
        assert_eq!(detect_definition_term(&[".. note::", "   Body"], 0), None);
        assert_eq!(detect_definition_term(&[">>> f()", "    1"], 0), None);
    }
}
