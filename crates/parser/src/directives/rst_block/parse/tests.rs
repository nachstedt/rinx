//! What a directive written in reStructuredText is read as, through every
//! kind of directive.

use super::*;
use crate::parse_document;
use rinx_ast::{CodeBlockSource, CodeLanguage, Directive, Domain};

/// A plain toctree document entry spanning the whole of source line
/// `line`, which is the shape `parse_toctree` produces for an unindented
/// entry written under a top-level directive.
fn toc_document_entry(docname: &str, line: u32) -> rinx_ast::TocEntry {
    let column_end = u32::try_from(docname.chars().count()).unwrap_or(0) + 4;
    rinx_ast::TocEntry::Document {
        title: None,
        docname: docname.to_string(),
        span: Some(rinx_ast::Span::new(
            rinx_ast::Position::new(line, 4),
            rinx_ast::Position::new(line, column_end),
        )),
    }
}

/// Dispatches `.. name:: argument` over the indented `body` through
/// [`try_parse_directive`] with throwaway state, returning the one node and
/// any diagnostics.
fn dispatch(name: &str, argument: &str, body: &[&str]) -> (Node, Diagnostics) {
    let (nodes, diagnostics) = dispatch_all(name, argument, body);
    let [node] = <[Node; 1]>::try_from(nodes).expect("exactly one node");
    (node, diagnostics)
}

/// [`dispatch`] for a directive answering with any number of nodes.
fn dispatch_all(name: &str, argument: &str, body: &[&str]) -> (Vec<Node>, Diagnostics) {
    let marker = format!(".. {name}:: {argument}");
    let lines: Vec<&str> = std::iter::once(marker.as_str())
        .chain(body.iter().copied())
        .collect();
    let mut section_levels = SectionLevels::default();
    let mut diagnostics = Diagnostics::default();
    let (_, nodes) = try_parse_directive(
        &lines,
        0,
        &mut section_levels,
        &mut diagnostics,
        &ParseCtx::with_domain(Domain::Py),
    )
    .expect("a directive marker");
    (nodes, diagnostics)
}

#[test]
fn test_try_parse_directive_reaches_a_parser_for_every_spelling_in_the_table() {
    // Given / When / Then — whatever each parser makes of a bare argument
    // and body, none of them may fall through to an unknown directive
    for spec in crate::directives::directive_specs() {
        for name in spec.names {
            let (nodes, _) = dispatch_all(name, "x", &["   content"]);
            assert!(
                !nodes.iter().any(|node| matches!(
                    node,
                    Node::Directive {
                        directive: Directive::Unknown { .. },
                        ..
                    }
                )),
                "`{name}` fell through to an unknown directive: {nodes:?}"
            );
        }
    }
}

#[test]
fn test_a_std_directive_reads_the_same_bare_and_qualified_with_its_domain() {
    for (name, rest) in [
        ("program", ":: greet\n"),
        ("option", ":: -v\n\n   Greets verbosely.\n"),
        ("cmdoption", ":: -v\n\n   Greets verbosely.\n"),
        ("glossary", "::\n   :sorted:\n\n   term\n      Its text.\n"),
    ] {
        // Given
        let bare = crate::parse_document("test.rst", &format!(".. {name}{rest}"));

        // When
        let qualified = crate::parse_document("test.rst", &format!(".. std:{name}{rest}"));

        // Then
        assert!(qualified.diagnostics.is_empty(), "{name}: {qualified:?}");
        assert_eq!(qualified.nodes, bare.nodes, "{name}");
    }
}

#[test]
fn test_try_parse_directive_reads_no_option_after_the_blank_line_below_the_directive() {
    // Given — a code block *showing* roles: its content starts after the
    // blank line, so docutils reads no option there
    let input = ".. code-block:: rst\n\n   :ref:`label`\n   :term:`word`\n";

    // When
    let doc = crate::parse_document("test.rst", input);

    // Then
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let [
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        },
    ] = doc.nodes.as_slice()
    else {
        panic!("Expected one code block, got {:?}", doc.nodes);
    };
    assert_eq!(block.content, ":ref:`label`\n:term:`word`");
}

#[test]
fn test_try_parse_directive_reads_an_option_directly_below_the_directive() {
    // Given
    let input = ".. code-block:: rst\n   :linenos:\n\n   :ref:`label`\n";

    // When
    let doc = crate::parse_document("test.rst", input);

    // Then
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let [
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        },
    ] = doc.nodes.as_slice()
    else {
        panic!("Expected one code block, got {:?}", doc.nodes);
    };
    assert!(block.linenos);
    assert_eq!(block.content, ":ref:`label`");
}

#[test]
fn test_try_parse_directive_dispatches_a_known_directive() {
    // Given
    let body = ["   term", "      Definition."];

    // When
    let (node, _) = dispatch("glossary", "", &body);

    // Then
    assert!(matches!(
        node,
        Node::Directive {
            directive: Directive::Glossary { .. },
            ..
        }
    ));
}

#[test]
fn test_try_parse_directive_dispatches_the_doctest_family() {
    // Given
    let body = ["", "   >>> 1"];

    // When
    let (node, _) = dispatch("doctest", "", &body);

    // Then
    assert!(matches!(
        node,
        Node::Directive {
            directive: Directive::DocTest(_),
            ..
        }
    ));
}

#[test]
fn test_try_parse_directive_routes_both_code_block_spellings() {
    // Given — Sphinx's name and docutils' name for one construct
    let body = ["   print(1)"];

    // When
    let (sphinx_spelling, _) = dispatch("code-block", "python", &body);
    let (docutils_spelling, _) = dispatch("code", "python", &body);

    // Then — both reach the same variant, tagged with who wrote them
    let Node::Directive {
        directive: Directive::CodeBlock(sphinx),
        ..
    } = sphinx_spelling
    else {
        panic!("Expected CodeBlock, got {sphinx_spelling:?}");
    };
    let Node::Directive {
        directive: Directive::CodeBlock(docutils),
        ..
    } = docutils_spelling
    else {
        panic!("Expected CodeBlock, got {docutils_spelling:?}");
    };
    assert_eq!(sphinx.source, CodeBlockSource::CodeBlock);
    assert_eq!(docutils.source, CodeBlockSource::Code);
}

#[test]
fn test_try_parse_directive_falls_back_to_unknown() {
    // Given — this is what the benchmark counts as unsupported.
    let body = ["   content"];

    // When
    let (node, diagnostics) = dispatch("not-a-real-directive", "arg", &body);

    // Then — the name and body are kept for the visible error block the
    // renderer draws, and the fall-through is reported rather than silent
    match node {
        Node::Directive {
            directive:
                Directive::Unknown {
                    name,
                    argument,
                    body,
                    source,
                },
            ..
        } => {
            assert_eq!(name, "not-a-real-directive");
            assert_eq!(argument, "arg");
            assert_eq!(body, "content");
            assert_eq!(source, ".. not-a-real-directive:: arg\n   content");
        }
        other => panic!("expected an unknown directive, got {other:?}"),
    }
    let (found, _, _) = diagnostics.into_parts();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, rinx_ast::DiagnosticCode::DirectiveUnknown);
    assert_eq!(
        found[0].message,
        "unknown directive type 'not-a-real-directive'"
    );
}

#[test]
fn test_an_unknown_domain_qualified_directive_names_itself_as_written() {
    // Given — a domain this build does not have
    let source = ".. cpp:class:: Widget\n";

    // When
    let document = crate::parse_document("index.rst", source);

    // Then — the prefix is part of the subject, since the name it qualifies
    // is meaningless without it
    let subjects: Vec<_> = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.subject.clone())
        .collect();
    assert_eq!(
        subjects,
        [Some(rinx_ast::DiagnosticSubject::Directive(
            "cpp:class".to_string()
        ))]
    );
}

#[test]
fn test_try_parse_directive_routes_needsequence_to_the_sequence_parser() {
    // Given — no schema is in hand here, so the relation is unknown and the
    // diagram degrades; what matters is which parser said so
    let body = ["   :start: COMP_UI", "   :link_types: sends"];

    // When
    let (_, diagnostics) = dispatch("needsequence", "Startup", &body);

    // Then
    let (found, _, _) = diagnostics.into_parts();
    let codes: Vec<_> = found.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [rinx_ast::DiagnosticCode::EntitySequenceUnknownRelation]
    );
}

#[test]
fn test_try_parse_directive_refuses_needservice_by_name_rather_than_as_unknown() {
    // Given
    let body = ["   :query: repo:useblocks/sphinx-needs"];

    // When
    let (node, diagnostics) = dispatch("needservice", "github-issues", &body);

    // Then
    assert!(matches!(
        node,
        Node::Directive { directive: Directive::Malformed { ref name, .. }, .. } if name == "needservice"
    ));
    let (found, _, _) = diagnostics.into_parts();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].code,
        rinx_ast::DiagnosticCode::NeedServiceUnsupported
    );
}

#[test]
fn test_try_parse_directive_forwards_diagnostics() {
    // Given
    let body = ["   :bogus:", "", "   >>> 1"];

    // When
    let (_, diagnostics) = dispatch("doctest", "", &body);

    // Then
    assert!(!diagnostics.is_empty());
}

#[test]
fn test_parse_creates_admonition() {
    // Given
    let input = ".. note::\n\n   This is a note.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::Directive {
        directive: Directive::Admonition {
            kind, title, body, ..
        },
        ..
    } = &doc.nodes[0]
    {
        assert_eq!(kind, &rinx_ast::AdmonitionKind::Note);
        assert_eq!(title, &None);
        assert_eq!(body.len(), 1);
    } else {
        panic!("Expected Admonition directive");
    }
}

#[test]
fn test_parse_creates_admonition_with_title() {
    // Given
    let input = ".. admonition:: My Title\n\n   Custom content.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::Directive {
        directive: Directive::Admonition { kind, title, .. },
        ..
    } = &doc.nodes[0]
    {
        assert_eq!(kind, &rinx_ast::AdmonitionKind::Admonition);
        assert_eq!(
            title,
            &Some(vec![rinx_ast::InlineNode::Text("My Title".to_string())])
        );
    } else {
        panic!("Expected Admonition directive");
    }
}

#[test]
fn test_parse_creates_collapsible_admonition() {
    // Given
    let input = ".. note::\n   :collapsible:\n\n   Content.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::Directive {
        directive: Directive::Admonition { collapsible, .. },
        ..
    } = &doc.nodes[0]
    {
        assert_eq!(collapsible, &Some(false));
    } else {
        panic!("Expected Admonition directive");
    }
}

#[test]
fn test_parse_creates_collapsible_open_admonition() {
    // Given
    let input = ".. note::\n   :collapsible: open\n\n   Content.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::Directive {
        directive: Directive::Admonition { collapsible, .. },
        ..
    } = &doc.nodes[0]
    {
        assert_eq!(collapsible, &Some(true));
    } else {
        panic!("Expected Admonition directive");
    }
}

#[test]
fn test_parse_creates_directive() {
    // Given
    let input = ".. toctree::\n   \n   team_a/index\n   team_b/index\n\nNext Para";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        doc.nodes[0],
        Node::directive(Directive::Toctree(rinx_ast::Toctree {
            entries: vec![
                toc_document_entry("team_a/index", 3),
                toc_document_entry("team_b/index", 4),
            ],
            options: rinx_ast::ToctreeOptions::default(),
        }))
    );
    assert_eq!(
        doc.nodes[1],
        Node::paragraph(vec![rinx_ast::InlineNode::Text("Next Para".to_string())])
    );
}

#[test]
fn test_parse_creates_directive_with_maxdepth() {
    // Given
    let input = ".. toctree::\n   :maxdepth: 2\n   \n   team_a/index\n   team_b/index\n\nNext Para";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(
        doc.nodes[0],
        Node::directive(Directive::Toctree(rinx_ast::Toctree {
            entries: vec![
                toc_document_entry("team_a/index", 4),
                toc_document_entry("team_b/index", 5),
            ],
            options: rinx_ast::ToctreeOptions {
                maxdepth: std::num::NonZeroUsize::new(2),
                ..rinx_ast::ToctreeOptions::default()
            },
        }))
    );
    assert_eq!(
        doc.nodes[1],
        Node::paragraph(vec![rinx_ast::InlineNode::Text("Next Para".to_string())])
    );
}

#[test]
fn test_parse_directive_with_argument_and_trailing_indents() {
    // Given
    let input = ".. code-block:: rust\n\n   let x = 1;\n   \n   let y = 2;\n\n";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    let Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    } = &doc.nodes[0]
    else {
        panic!("Expected CodeBlock, got {:?}", doc.nodes[0]);
    };
    assert_eq!(block.language, CodeLanguage::parse("rust"));
    assert_eq!(block.content, "let x = 1;\n\nlet y = 2;");
}

#[test]
fn test_parse_creates_index_directive() {
    // Given
    let input = ".. index:: single: execution\n\nNext Para";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    if let Node::Directive {
        directive: Directive::Index { entries, .. },
        ..
    } = &doc.nodes[0]
    {
        assert_eq!(entries.len(), 1);
    } else {
        panic!("Expected Index directive, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_creates_plantuml_directive_with_hash() {
    // Given
    let input = ".. plantuml::\n\n   A -> B\n   B -> C\n\nNext Para";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);

    let Node::Directive {
        directive: Directive::Uml(uml),
        ..
    } = &doc.nodes[0]
    else {
        panic!("expected a diagram, found {:?}", doc.nodes[0]);
    };
    assert_eq!(uml.source, rinx_ast::UmlSource::PlantUml);
    assert_eq!(uml.template, "A -> B\nB -> C");
    assert_eq!(
        doc.nodes[1],
        Node::paragraph(vec![rinx_ast::InlineNode::Text("Next Para".to_string())])
    );
}

#[test]
fn test_parse_code_block_directive_with_language() {
    // Given
    let input = ".. code-block:: python

    x = 1
";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    let Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    } = &doc.nodes[0]
    else {
        panic!("Expected CodeBlock, got {:?}", doc.nodes[0]);
    };
    assert_eq!(block.language, CodeLanguage::parse("python"));
    assert_eq!(block.content, "x = 1");
}

#[test]
fn test_parse_code_block_directive_without_language() {
    // Given
    let input = ".. code-block::

    x = 1
";

    // When
    let doc = parse_document("test.rst", input);

    // Then — an argumentless block inherits rather than naming nothing
    assert_eq!(doc.nodes.len(), 1);
    let Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    } = &doc.nodes[0]
    else {
        panic!("Expected CodeBlock, got {:?}", doc.nodes[0]);
    };
    assert_eq!(block.language, CodeLanguage::Inherit);
    assert_eq!(block.content, "x = 1");
}

/// The line `map` records for every domain object in `nodes`, in
/// document order.
fn object_lines(nodes: &[Node], map: &rinx_ast::SourceMap) -> Vec<Option<u32>> {
    let mut lines = Vec::new();
    rinx_ast::walk_nodes(nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::DomainObject { .. },
            block,
        } = node
        {
            lines.push(
                block
                    .and_then(|id| map.block_lines(id))
                    .map(|span| span.start.line),
            );
        }
    });
    lines
}

#[test]
fn test_parse_records_every_domain_objects_marker_line() {
    // Given — one object of each family, a method nested in a class
    let input = "\
.. py:module:: shapes

.. py:class:: Circle

   .. py:method:: area()

.. c:function:: int draw(void)

.. option:: --verbose
";

    // When
    let (doc, map) = crate::parse_placed("test.rst", input);

    // Then
    assert_eq!(
        object_lines(&doc.nodes, &map),
        vec![Some(1), Some(3), Some(5), Some(7), Some(9)]
    );
}

#[test]
fn test_parse_records_the_whole_marker_line_as_an_objects_span() {
    // When
    let (doc, map) = crate::parse_placed("test.rst", ".. py:function:: greet(name)\n");

    // Then
    let Some(Node::Directive {
        directive: Directive::DomainObject { .. },
        block,
    }) = doc.nodes.first()
    else {
        panic!("expected a domain object, got {:?}", doc.nodes);
    };
    assert_eq!(
        block.and_then(|id| map.block_lines(id)),
        Some(rinx_ast::Span::new(
            rinx_ast::Position::new(1, 1),
            rinx_ast::Position::new(1, 29)
        ))
    );
}
