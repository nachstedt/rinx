//! End-to-end `parse()` tests for the block level: headings, paragraphs,
//! targets, literal blocks, doctest blocks and transitions, and how they
//! interact. Kept separate from [`super::dispatch`]'s own unit tests purely
//! for file size.

use crate::parse_document;
use rinx_ast::TargetName;
use rinx_ast::{CodeLanguage, DiagnosticCode, Directive, InlineNode, Named, Node, Position, Span};

#[test]
fn test_parse_returns_empty_document_for_empty_input() {
    // Given
    let input = "";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 0);
}

#[test]
fn test_parse_creates_paragraph_node() {
    // Given
    let input = "Just some\ntext";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert_eq!(
        doc.nodes[0],
        Node::paragraph(vec![InlineNode::Text("Just some\ntext".to_string())])
    );
}

#[test]
fn test_parse_creates_mixed_nodes_for_heading_and_paragraph() {
    // Given
    let input = "Title\n=====\n\nText.";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        crate::placed_heading(&doc.nodes[0], &map),
        (
            1,
            vec![InlineNode::Text("Title".to_string())],
            Some(Span::new(Position::new(1, 1), Position::new(1, 6)))
        )
    );
    assert_eq!(
        crate::unplaced_node(&doc.nodes[1]),
        Node::paragraph(vec![InlineNode::Text("Text.".to_string())])
    );
}

#[test]
fn test_parse_creates_paragraph_for_shorter_underline() {
    // Given
    let input = "Long Heading\n===";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert_eq!(
        doc.nodes[0],
        Node::paragraph(vec![InlineNode::Text("Long Heading\n===".to_string())])
    );
}

#[test]
fn test_parse_ignores_trailing_whitespace_for_heading() {
    // Given — trailing only: an *indented* underline is a definition, as in
    // docutils, which matches adornments in column 0
    let input = "Heading  \n=======  \n\nNext";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        crate::placed_heading(&doc.nodes[0], &map),
        (
            1,
            vec![InlineNode::Text("Heading".to_string())],
            Some(Span::new(Position::new(1, 1), Position::new(1, 10)))
        )
    );
    assert_eq!(
        crate::unplaced_node(&doc.nodes[1]),
        Node::paragraph(vec![InlineNode::Text("Next".to_string())])
    );
}

#[test]
fn test_parse_creates_multiple_paragraphs_ignoring_blank_lines() {
    // Given
    let input = "Para 1\n\n\nPara 2\n\nPara 3";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 3);
    assert_eq!(
        doc.nodes[0],
        Node::paragraph(vec![InlineNode::Text("Para 1".to_string())])
    );
    assert_eq!(
        doc.nodes[1],
        Node::paragraph(vec![InlineNode::Text("Para 2".to_string())])
    );
    assert_eq!(
        doc.nodes[2],
        Node::paragraph(vec![InlineNode::Text("Para 3".to_string())])
    );
}

#[test]
fn test_parse_handles_carriage_returns_gracefully() {
    // Given
    let input = "Heading\r\n=======\r\n\r\nPara\r\nline 2";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        crate::placed_heading(&doc.nodes[0], &map),
        (
            1,
            vec![InlineNode::Text("Heading".to_string())],
            Some(Span::new(Position::new(1, 1), Position::new(1, 8)))
        )
    );
    assert_eq!(
        crate::unplaced_node(&doc.nodes[1]),
        Node::paragraph(vec![InlineNode::Text("Para\nline 2".to_string())])
    );
}

#[test]
fn test_parse_ends_a_line_at_a_lone_carriage_return() {
    // Given classic Mac line endings, which docutils splits like `\n`
    let input = "Heading\r=======\r\rPara\rline 2\r\r.. unknown-thing::";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 3);
    assert_eq!(
        crate::placed_heading(&doc.nodes[0], &map).2,
        Some(Span::new(Position::new(1, 1), Position::new(1, 8)))
    );
    assert_eq!(
        crate::unplaced_node(&doc.nodes[1]),
        Node::paragraph(vec![InlineNode::Text("Para\nline 2".to_string())])
    );
    let unknown = doc
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagnosticCode::DirectiveUnknown)
        .expect("the unknown directive is reported");
    assert_eq!(unknown.span.map(|span| span.start.line), Some(7));
}

#[test]
fn test_parse_reads_a_form_feed_and_a_vertical_tab_as_a_space() {
    for separator in ['\u{c}', '\u{b}'] {
        // Given a control character everywhere the markup needs a space
        let input =
            format!("-{separator}item\n\n..{separator}unknown-thing::\n\n::\n\n  a{separator}b\n");

        // When
        let doc = parse_document("test.rst", &input);

        // Then the document is the one written with spaces, positions included
        let spaced = parse_document("test.rst", &input.replace(separator, " "));
        assert_eq!(doc, spaced);
        assert!(matches!(doc.nodes[0], Node::BulletList { .. }));
        assert_eq!(doc.diagnostics.len(), 1);
        assert_eq!(
            doc.diagnostics[0].span.map(|span| span.start),
            Some(Position::new(3, 1))
        );
    }
}

#[test]
fn test_parse_creates_target_node_for_explicit_target() {
    // Given
    let input = ".. _my-target:\n\nSome text.";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    let Node::Target {
        name,
        destination,
        block,
    } = &doc.nodes[0]
    else {
        panic!("expected a target, found {:?}", doc.nodes[0]);
    };
    assert_eq!(name.value(), &TargetName::new("my-target"));
    assert_eq!(*destination, None);
    assert_eq!(
        block.and_then(|id| map.block_lines(id)),
        Some(Span::new(Position::new(1, 1), Position::new(1, 15)))
    );
    assert_eq!(
        crate::unplaced_node(&doc.nodes[1]),
        Node::paragraph(vec![InlineNode::Text("Some text.".to_string())])
    );
}

#[test]
fn test_parse_creates_external_target_node() {
    // Given
    let input = ".. _my-link: https://example.com\n\nSome text.";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    let Node::Target {
        name,
        destination,
        block,
    } = &doc.nodes[0]
    else {
        panic!("expected a target, found {:?}", doc.nodes[0]);
    };
    assert_eq!(name.value(), &TargetName::new("my-link"));
    assert_eq!(
        *destination,
        Some(rinx_ast::LinkDestination::Uri(
            "https://example.com".to_string()
        ))
    );
    assert_eq!(
        block.and_then(|id| map.block_lines(id)),
        Some(Span::new(Position::new(1, 1), Position::new(1, 33)))
    );
}

#[test]
fn test_parse_creates_indented_external_target_node() {
    // Given
    let input = ".. _my-link:\n   https://example.com\n\nSome text.";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    let Node::Target {
        name,
        destination,
        block,
    } = &doc.nodes[0]
    else {
        panic!("expected a target, found {:?}", doc.nodes[0]);
    };
    assert_eq!(name.value(), &TargetName::new("my-link"));
    assert_eq!(
        *destination,
        Some(rinx_ast::LinkDestination::Uri(
            "https://example.com".to_string()
        ))
    );
    assert_eq!(
        block.and_then(|id| map.block_lines(id)),
        Some(Span::new(Position::new(1, 1), Position::new(2, 23)))
    );
}

#[test]
fn test_parse_paragraph_breaks_at_overline() {
    // Given — an adornment of fewer than four characters, so the paragraph
    // line above it cannot itself be read as a too-short-underlined heading
    // (see `headings.rs`) and the overlined form below is the only heading.
    let input = "Para text.\n###\nHi\n###";
    // When
    let (doc, map) = crate::parse_placed("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        crate::unplaced_node(&doc.nodes[0]),
        Node::paragraph(vec![InlineNode::Text("Para text.".to_string())])
    );
    assert_eq!(
        crate::placed_heading(&doc.nodes[1], &map),
        (
            1,
            vec![InlineNode::Text("Hi".to_string())],
            Some(Span::new(Position::new(3, 1), Position::new(3, 3)))
        )
    );
}

#[test]
fn test_parse_keeps_a_literal_block_containing_prompts_literal() {
    // Given — THE case this feature must not break. A `::`-introduced
    // block is a literal block in docutils, never a doctest block, and
    // Sphinx does not execute it. In the CPython corpus 1711 nodes have
    // this shape against 448 real doctest blocks, so a detector that fired
    // here would make a great deal of illustrative code suddenly runnable.
    let input = "Example::\n\n    >>> 1 + 1\n    2\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then — paragraph plus LiteralBlock; no DoctestBlock anywhere.
    assert_eq!(doc.nodes.len(), 2);
    assert!(matches!(doc.nodes[1], Node::LiteralBlock { .. }));
    assert!(
        !doc.nodes
            .iter()
            .any(|n| matches!(n, Node::DoctestBlock { .. }))
    );
}

#[test]
fn test_parse_creates_a_doctest_block_after_a_single_colon() {
    // Given — the real-world shape: one colon, so a block quote rather
    // than a literal block, and the indented run is a doctest block.
    let input = "Use search rather than match:\n\n   >>> import re\n   >>> re.search('a', 'ba')\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    match &doc.nodes[1] {
        Node::BlockQuote {
            content,
            attribution: None,
            ..
        } => {
            assert_eq!(content.len(), 1);
            match &content[0] {
                Node::DoctestBlock { content: inner, .. } => {
                    assert_eq!(inner.body(), ">>> import re\n>>> re.search('a', 'ba')");
                }
                other => panic!("expected a doctest block, got {other:?}"),
            }
        }
        other => panic!("expected a block quote, got {other:?}"),
    }
}

#[test]
fn test_parse_creates_a_doctest_block_at_the_left_margin() {
    // Given
    let input = ">>> 1 + 1\n2\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert!(matches!(doc.nodes[0], Node::DoctestBlock { .. }));
}

#[test]
fn test_parse_leaves_a_mid_paragraph_prompt_as_prose() {
    // Given — a doctest block has to *start* a text block, in docutils and
    // here alike; 3 CPython paragraphs rely on this.
    let input = "Some prose.\n>>> f()\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert!(matches!(doc.nodes[0], Node::Paragraph { .. }));
}

#[test]
fn test_parse_keeps_a_transition_a_transition() {
    // Given — `>>>>` is four repeated punctuation characters.
    let input = "Before.\n\n>>>>\n\nAfter.\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert!(
        doc.nodes
            .iter()
            .any(|n| matches!(n, Node::Transition { .. }))
    );
    assert!(
        !doc.nodes
            .iter()
            .any(|n| matches!(n, Node::DoctestBlock { .. }))
    );
}

#[test]
fn test_parse_finds_a_doctest_block_nested_in_an_admonition() {
    // Given — directive bodies are parsed recursively, so bare blocks
    // inside them are found too (and `walk_nodes` reaches them later).
    let input = ".. note::\n\n   Try it:\n\n   >>> 1 + 1\n   2\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let mut found = false;
    rinx_ast::walk_nodes(&doc.nodes, &mut |node| {
        if matches!(node, Node::DoctestBlock { .. }) {
            found = true;
        }
    });
    assert!(found, "expected a doctest block inside the admonition");
}

#[test]
fn test_parse_separates_two_doctest_blocks_by_a_blank_line() {
    // Given
    let input = ">>> a = 1\n\n>>> b = 2\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert!(
        doc.nodes
            .iter()
            .all(|n| matches!(n, Node::DoctestBlock { .. }))
    );
}

#[test]
fn test_parse_double_colon_paragraph_emits_literal_block() {
    // Given: a paragraph ending with :: followed by an indented block
    let input = "Here is some code::\n\n    def hello():\n        pass\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then: two nodes — paragraph (with :: reduced to :) and LiteralBlock
    assert_eq!(doc.nodes.len(), 2);
    if let Node::Paragraph {
        content: inlines, ..
    } = &doc.nodes[0]
    {
        let text = match &inlines[0] {
            InlineNode::Text(t) => t.as_str(),
            other => panic!("Expected Text inline, got {other:?}"),
        };
        assert_eq!(text, "Here is some code:");
    } else {
        panic!("Expected Paragraph, got {:?}", doc.nodes[0]);
    }
    if let Node::LiteralBlock {
        language, content, ..
    } = &doc.nodes[1]
    {
        assert_eq!(language, &CodeLanguage::Inherit);
        assert_eq!(content, "def hello():\n    pass");
    } else {
        panic!("Expected LiteralBlock, got {:?}", doc.nodes[1]);
    }
}

#[test]
fn test_parse_standalone_double_colon_suppresses_paragraph() {
    // Given: a line of only "::" introduces a literal block with no visible paragraph
    let input = "::\n\n    verbatim content\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then: only the LiteralBlock is emitted (no paragraph)
    assert_eq!(doc.nodes.len(), 1);
    if let Node::LiteralBlock {
        language, content, ..
    } = &doc.nodes[0]
    {
        assert_eq!(language, &CodeLanguage::Inherit);
        assert_eq!(content, "verbatim content");
    } else {
        panic!("Expected LiteralBlock, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_double_colon_strips_to_single_colon() {
    // Given: text followed by "::" — the "::" becomes ":"
    let input = "Example::\n\n    content\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    if let Node::Paragraph {
        content: inlines, ..
    } = &doc.nodes[0]
    {
        let text = match &inlines[0] {
            InlineNode::Text(t) => t.as_str(),
            other => panic!("Expected Text, got {other:?}"),
        };
        assert_eq!(text, "Example:");
    } else {
        panic!("Expected Paragraph, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_double_colon_after_a_space_is_dropped_whole() {
    // Given: the partially minimized form, "::" after a space
    let input = "Text ::\n\n    code\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then: as in docutils, the paragraph keeps no colon at all
    assert_eq!(
        doc.nodes,
        [
            Node::paragraph(vec![InlineNode::Text("Text".into())]),
            Node::LiteralBlock {
                language: CodeLanguage::Inherit,
                content: "code".into(),
                block: None,
            },
        ]
    );
}

#[test]
fn test_parse_escaped_double_colon_introduces_no_literal_block() {
    // Given: a backslash escaping the first colon of "::"
    let input = "Text\\::\n\n    code\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then: as in docutils, the paragraph keeps both colons and the indented
    // line is a block quote
    assert_eq!(
        doc.nodes,
        [
            Node::paragraph(vec![InlineNode::Text("Text::".into())]),
            Node::BlockQuote {
                content: vec![Node::paragraph(vec![InlineNode::Text("code".into())])],
                attribution: None,
                block: None,
            },
        ]
    );
}

#[test]
fn test_parse_literal_block_preserves_internal_blank_lines() {
    // Given: blank lines inside the block must be kept
    let input = "Example::\n\n    line one\n\n    line three\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 2);
    if let Node::LiteralBlock { content, .. } = &doc.nodes[1] {
        assert_eq!(content, "line one\n\nline three");
    } else {
        panic!("Expected LiteralBlock, got {:?}", doc.nodes[1]);
    }
}

#[test]
fn test_parse_literal_block_strips_common_indentation() {
    // Given: all lines indented 4 spaces; inner block adds 4 more
    let input = "Example::\n\n    outer\n        inner\n    outer again\n";
    // When
    let doc = parse_document("test.rst", input);
    // Then: 4 spaces stripped from all lines; inner keeps its extra 4
    assert_eq!(doc.nodes.len(), 2);
    if let Node::LiteralBlock { content, .. } = &doc.nodes[1] {
        assert_eq!(content, "outer\n    inner\nouter again");
    } else {
        panic!("Expected LiteralBlock, got {:?}", doc.nodes[1]);
    }
}

#[test]
fn test_parse_bodyless_index_directive_inside_glossary_does_not_swallow_following_paragraph() {
    // Given — mirrors real CPython usage (Doc/glossary.rst): a bodyless
    // `.. index::` directive nested inside a glossary term's definition,
    // immediately followed by a plain paragraph at the SAME indentation
    // (not a deeper one). Before the indentation-depth fix, the
    // paragraph was swallowed into the directive's body and mis-parsed
    // as bogus index entries.
    let input = "\
.. glossary::

   magic method
      .. index:: pair: magic; method

      An informal synonym for something.
";
    // When
    let doc = parse_document("test.rst", input);
    // Then
    assert_eq!(doc.nodes.len(), 1);
    let Node::Directive {
        directive: rinx_ast::Directive::Glossary { entries, .. },
        ..
    } = &doc.nodes[0]
    else {
        panic!("Expected Glossary directive, got {:?}", doc.nodes[0]);
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].terms[0].text, "magic method");
    assert_eq!(entries[0].terms.len(), 1);
    // The definition must contain the Index directive AND the paragraph
    // as two separate sibling nodes — not one node with the paragraph's
    // text corrupted into bogus index entries.
    assert_eq!(entries[0].definition.len(), 2);
    assert!(matches!(
        entries[0].definition[0],
        Node::Directive {
            directive: rinx_ast::Directive::Index { .. },
            ..
        }
    ));
    assert_eq!(
        entries[0].definition[1],
        Node::paragraph(vec![InlineNode::Text(
            "An informal synonym for something.".to_string()
        )])
    );
    // No diagnostics about invalid/unknown index entries should be emitted.
    assert!(
        !doc.diagnostics
            .iter()
            .any(|d| d.message.contains(".. index::") || d.message.contains("index:"))
    );
}

#[test]
fn test_parse_reads_a_math_directive_with_a_label() {
    // Given a labeled display equation
    let input = ".. math::\n   :label: euler\n\n   e^{i\\pi} + 1 = 0\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let rinx_ast::Node::Directive {
        directive:
            rinx_ast::Directive::Math {
                parts,
                label,
                nowrap,
                ..
            },
        ..
    } = &doc.nodes[0]
    else {
        panic!("expected a math directive, got {:?}", doc.nodes[0]);
    };
    assert_eq!(parts, &vec!["e^{i\\pi} + 1 = 0".to_string()]);
    assert_eq!(
        label.as_ref().map(rinx_ast::Named::value),
        Some(&TargetName::new("euler"))
    );
    assert!(!nowrap);
}

#[test]
fn test_parse_reads_an_inline_math_role_keeping_its_backslashes() {
    // Given inline math whose LaTeX is nothing but escapes — the case where
    // the escape-marker round trip would silently eat the content
    let input = "The angle :math:`\\alpha \\\\ \\beta` matters.\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then the backslashes survive verbatim, as they do in an inline literal
    let Node::Paragraph { content: nodes, .. } = &doc.nodes[0] else {
        panic!("expected a paragraph, got {:?}", doc.nodes[0]);
    };
    assert!(
        nodes.iter().any(|node| matches!(
            node,
            InlineNode::Math { latex, .. } if latex == "\\alpha \\\\ \\beta"
        )),
        "{nodes:?}"
    );
}

#[test]
fn test_parse_reads_an_eq_role() {
    // Given a reference to a labeled equation
    let input = "See :eq:`euler` above.\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let Node::Paragraph { content: nodes, .. } = &doc.nodes[0] else {
        panic!("expected a paragraph");
    };
    assert!(
        nodes.iter().any(|node| matches!(
            node,
            InlineNode::EquationReference { label, .. } if label == "euler"
        )),
        "{nodes:?}"
    );
}

#[test]
fn test_parse_does_not_recognize_a_math_role_inside_an_inline_literal() {
    // Given the role spelled out inside an inline literal
    let input = "Write ``:math:`x``` to show the markup.\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then it stays literal text, not an equation
    let Node::Paragraph { content: nodes, .. } = &doc.nodes[0] else {
        panic!("expected a paragraph");
    };
    assert!(
        !nodes
            .iter()
            .any(|node| matches!(node, InlineNode::Math { .. })),
        "{nodes:?}"
    );
}

#[test]
fn test_parse_places_a_math_directive_nested_in_an_admonition() {
    // Given an equation inside a note, so the body was dedented before parsing
    let input = ".. note::\n\n   .. math::\n\n      a = b\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then the span points at the nested directive's real line (3), not line 1
    let rinx_ast::Node::Directive {
        directive: rinx_ast::Directive::Admonition { body, .. },
        ..
    } = &doc.nodes[0]
    else {
        panic!("expected an admonition, got {:?}", doc.nodes[0]);
    };
    let rinx_ast::Node::Directive {
        directive: rinx_ast::Directive::Math { span, .. },
        ..
    } = &body[0]
    else {
        panic!("expected a nested math directive, got {:?}", body[0]);
    };
    assert_eq!(
        span.expect("a nested math directive should carry a span")
            .start
            .line,
        5
    );
}

#[test]
fn test_parse_points_a_math_directive_span_past_its_option_lines() {
    // Given a labeled equation: the body opens with `:label:` on line 5, and
    // the equation itself is on line 7
    let input = "T\n=\n\n.. math::\n   :label: euler\n\n   a = b\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then the span names the equation's line, not the option line above it —
    // a LaTeX error is about the LaTeX
    let rinx_ast::Node::Directive {
        directive: rinx_ast::Directive::Math { span, .. },
        ..
    } = &doc.nodes[1]
    else {
        panic!("expected a math directive, got {:?}", doc.nodes[1]);
    };
    let span = span.expect("a math directive should carry a span");
    assert_eq!(span.start.line, 7);
    assert_eq!(span.start.column, 4);
    // ... and ends at the end of `a = b`, not one indent width further
    assert_eq!(span.end.column, 9);
}

#[test]
fn test_parse_points_a_math_directive_span_at_the_first_of_several_equations() {
    // Given two equations after an option line
    let input = ".. math::\n   :label: pair\n\n   a = b\n\n   c = d\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then the span names the first equation's line
    let rinx_ast::Node::Directive {
        directive: rinx_ast::Directive::Math { span, .. },
        ..
    } = &doc.nodes[0]
    else {
        panic!("expected a math directive");
    };
    assert_eq!(
        span.expect("a math directive should carry a span")
            .start
            .line,
        4
    );
}

#[test]
fn test_parse_recognizes_a_substitution_definition_and_reference_end_to_end() {
    // Given — the definition follows its (only) use, the common real-world
    // shape, and what the benchmark corpus mis-tallied as an unsupported
    // `|release| replace` directive before this feature existed.
    let input = "Version |release| is current.\n\n.. |release| replace:: 3.13.0\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then — the reference is spliced with the definition's resolved
    // content, and the definition itself produces no separate visible node.
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        doc.nodes[0],
        Node::paragraph(vec![
            InlineNode::Text("Version ".to_string()),
            InlineNode::Text("3.13.0".to_string()),
            InlineNode::Text(" is current.".to_string()),
        ])
    );
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn test_parse_reports_an_undefined_substitution_reference() {
    // Given
    let input = "No |such-thing| here.\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(
        doc.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![rinx_ast::DiagnosticCode::SubstitutionUndefined]
    );
}

/// Where the `:name:` and `:label:` values of `input` were written, in
/// document order: one entry per name-bearing directive.
fn written_name_spans(input: &str) -> Vec<Option<Span>> {
    let crate::Parsed {
        document: doc,
        source_map,
    } = crate::parse("test.rst", input, &crate::ParseCtx::default());
    let span =
        |name: &Named<rinx_ast::TargetName>| name.id().and_then(|id| source_map.name_span(id));
    let mut spans = Vec::new();
    rinx_ast::walk_nodes(&doc.nodes, &mut |node| match node {
        Node::Directive {
            directive: Directive::Figure(figure),
            ..
        } => {
            spans.push(figure.image.name.as_ref().and_then(span));
        }
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } => {
            spans.push(block.name.as_ref().and_then(span));
        }
        Node::Directive {
            directive: Directive::DataTable { name, .. } | Directive::Table { name, .. },
            ..
        } => {
            spans.push(name.as_ref().and_then(span));
        }
        Node::Directive {
            directive: Directive::Toctree(toctree),
            ..
        } => {
            spans.push(toctree.options.name.as_ref().and_then(span));
        }
        Node::Directive {
            directive: Directive::Math { label, .. },
            ..
        } => {
            spans.push(label.as_ref().and_then(span));
        }
        _ => {}
    });
    spans
}

/// A span on `line` from column `start` up to `end`.
fn columns(line: u32, start: u32, end: u32) -> Span {
    Span::new(Position::new(line, start), Position::new(line, end))
}

#[test]
fn test_parse_records_where_each_directive_s_name_was_written() {
    // Given — a name on a figure, a code block, a list table and a toctree
    let input = "\
.. figure:: a.png
   :name: fig-a

.. code-block:: python
   :name: snippet

   x = 1

.. list-table:: Sizes
   :name: sizes

   * - 1

.. toctree::
   :name: tree
";

    // When / Then
    assert_eq!(
        written_name_spans(input),
        vec![
            Some(columns(2, 11, 16)),
            Some(columns(5, 11, 18)),
            Some(columns(10, 11, 16)),
            Some(columns(15, 11, 15)),
        ]
    );
}

#[test]
fn test_parse_records_where_an_equation_s_label_was_written() {
    // Given — either spelling Sphinx takes
    let input = ".. math::\n   :label: euler\n\n   a = b\n\n.. math::\n   :name: pi\n\n   p\n";

    // When / Then
    assert_eq!(
        written_name_spans(input),
        vec![Some(columns(2, 12, 17)), Some(columns(7, 11, 13))]
    );
}

fn paragraph_text(node: &Node) -> &str {
    let Node::Paragraph { content, .. } = node else {
        panic!("Expected Paragraph, got {node:?}");
    };
    match content.as_slice() {
        [InlineNode::Text(text)] => text.as_str(),
        other => panic!("Expected one Text, got {other:?}"),
    }
}

fn codes(doc: &rinx_ast::Document) -> Vec<DiagnosticCode> {
    doc.diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn test_parse_warns_when_no_literal_block_follows_a_double_colon() {
    // Given
    let input = "Text::\n\nNext\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then — the paragraph keeps its ":" and no empty literal block is built
    assert_eq!(doc.nodes.len(), 2, "{:?}", doc.nodes);
    assert_eq!(paragraph_text(&doc.nodes[0]), "Text:");
    assert_eq!(paragraph_text(&doc.nodes[1]), "Next");
    assert_eq!(codes(&doc), [DiagnosticCode::LiteralBlockExpected]);
}

#[test]
fn test_parse_warns_when_a_double_colon_ends_the_input() {
    // Given / When / Then
    for input in ["Text::", "Text::\n", "Text::\n\n", "Text::\n\n\n\n"] {
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.nodes.len(), 1, "{input:?}: {:?}", doc.nodes);
        assert_eq!(
            codes(&doc),
            [DiagnosticCode::LiteralBlockExpected],
            "{input:?}"
        );
    }
}

#[test]
fn test_parse_warns_for_a_standalone_double_colon_with_nothing_after_it() {
    // Given
    let input = "::\n\nNext\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1, "{:?}", doc.nodes);
    assert_eq!(paragraph_text(&doc.nodes[0]), "Next");
    assert_eq!(codes(&doc), [DiagnosticCode::LiteralBlockExpected]);
}

#[test]
fn test_parse_warns_for_a_double_colon_ending_a_list_item() {
    // Given
    let input = "- Item::\n\n- Two\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(codes(&doc), [DiagnosticCode::LiteralBlockExpected]);
}

#[test]
fn test_parse_places_the_missing_literal_block_warning_on_the_double_colon() {
    // Given — a two-line paragraph whose second line ends in "::"
    let input = "Some\ntext::\n\nNext\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let span = doc.diagnostics[0].span.expect("a span");
    assert_eq!(span.start, Position::new(2, 5));
    assert_eq!(span.end, Position::new(2, 7));
}

#[test]
fn test_parse_lets_noqa_suppress_the_missing_literal_block_warning() {
    // Given
    let input = ".. noqa: literal-block.expected\n\nText::\n\nNext\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let reported: Vec<_> =
        rinx_ast::retain_reportable(&doc.diagnostics, &doc.suppressions).collect();
    assert!(reported.is_empty(), "{reported:?}");
}

#[test]
fn test_parse_reads_a_quoted_literal_block() {
    // Given
    let input = "Text::\n\n> quoted\n> more\n\nNext\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 3, "{:?}", doc.nodes);
    let Node::LiteralBlock { content, .. } = &doc.nodes[1] else {
        panic!("Expected LiteralBlock, got {:?}", doc.nodes[1]);
    };
    assert_eq!(content, "> quoted\n> more");
    assert_eq!(paragraph_text(&doc.nodes[2]), "Next");
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
}

#[test]
fn test_parse_reads_the_line_ending_a_quoted_literal_block_as_its_own_block() {
    // Given — docutils' "Inconsistent literal block quoting."
    let input = "Text::\n\n> q\nr\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 3, "{:?}", doc.nodes);
    assert_eq!(paragraph_text(&doc.nodes[2]), "r");
    assert_eq!(
        crate::diagnostics::lines_reported(input, DiagnosticCode::LiteralBlockInconsistentQuoting),
        [4]
    );
}

#[test]
fn test_parse_reads_an_indented_line_after_a_quoted_literal_block_as_a_block_quote() {
    // Given — docutils' "Unexpected indentation."
    let input = "Text::\n\n> q\n  r\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert!(
        matches!(doc.nodes.last(), Some(Node::BlockQuote { .. })),
        "{:?}",
        doc.nodes
    );
    assert_eq!(
        crate::diagnostics::lines_reported(
            input,
            DiagnosticCode::LiteralBlockUnexpectedIndentation
        ),
        [4]
    );
}
