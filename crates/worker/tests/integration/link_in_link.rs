//! No `<a>` inside another, whatever inline content a link holds, which only
//! Markdown can write.
//!
//! Every kind of inline node is written in reStructuredText, resolved and
//! broken, and put in a link by hand; so is every paragraph of the
//! repository's own documents. A heading below a `.. contents::` is a link as
//! well, back to its entry there, which reStructuredText can put a link in.

use std::collections::BTreeSet;

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::{
    ChildMut, DiagnosticCode, Document, Domain, FragmentedPath, HyperlinkTarget, InlineNode,
    MarkdownLink, MarkdownTarget, Node, NumberReferenceRefusal, RoleRefusal, for_each_child_mut,
    inline_nodes,
};
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::ParseCtx;
use rinx_renderer::config::SiteConfig;
use rinx_renderer::{EmbeddedAssets, EntityTemplates};

use super::ast_round_trip::{corpus, parse_from_disk, repository_root};

/// How many kinds of [`InlineNode`] there are, the last [`kind`] and one.
const KINDS: usize = 35;

/// A number for each kind of inline node. A kind added later does not compile
/// here: number it, raise [`KINDS`] and write it in [`SAMPLES`].
const fn kind(node: &InlineNode) -> usize {
    match node {
        InlineNode::Text(_) => 0,
        InlineNode::Reference { .. } => 1,
        InlineNode::Hyperlink { .. } => 2,
        InlineNode::AnonymousReference { .. } => 3,
        InlineNode::AnonymousHyperlink { .. } => 4,
        InlineNode::Emphasis(_) => 5,
        InlineNode::Strong(_) => 6,
        InlineNode::Literal(_) => 7,
        InlineNode::Program(_) => 8,
        InlineNode::Script { .. } => 9,
        InlineNode::TitleReference(_) => 10,
        InlineNode::InternalTarget { .. } => 11,
        InlineNode::TermReference { .. } => 12,
        InlineNode::DomainObjectReference { .. } => 13,
        InlineNode::OptionReference { .. } => 14,
        InlineNode::AnyReference { .. } => 15,
        InlineNode::DocReference { .. } => 16,
        InlineNode::NumberReference { .. } => 17,
        InlineNode::RefusedRole { .. } => 18,
        InlineNode::RegistryReference { .. } => 19,
        InlineNode::DocutilsPepReference { .. } => 20,
        InlineNode::DocutilsRfcReference { .. } => 21,
        InlineNode::IndexReference { .. } => 22,
        InlineNode::DownloadReference { .. } => 23,
        InlineNode::EntityReference { .. } => 24,
        InlineNode::Math { .. } => 25,
        InlineNode::Code { .. } => 26,
        InlineNode::EquationReference { .. } => 27,
        InlineNode::SubstitutionReference { .. } => 28,
        InlineNode::InlineImage(_) => 29,
        InlineNode::RawHtml(_) => 30,
        InlineNode::LineBreak => 31,
        InlineNode::MarkdownLink(_) => 32,
        InlineNode::Strikethrough(_) => 33,
        InlineNode::Span { .. } => 34,
    }
}

/// Inline markup, and whether it is drawn as a link. A reference comes once
/// leading to something [`DEFINITIONS`] defines and once to nothing.
const SAMPLES: &[(&str, bool)] = &[
    ("plain", false),
    (":ref:`setup`", true),
    (":ref:`genindex`", true),
    (":ref:`nowhere`", true),
    ("setup_", true),
    ("nowhere_", true),
    ("`a <https://e.example/a>`_", true),
    ("anonymous__", true),
    ("`a <https://e.example/a>`__", true),
    ("`a <nowhere_>`__", true),
    ("*a*", false),
    ("**a**", false),
    ("``<a href=\"x\">a</a>``", false),
    (":program:`a`", false),
    (":sub:`a`", false),
    (":title-reference:`a`", false),
    ("_`a target`", false),
    (":term:`word`", true),
    (":term:`nowhere`", true),
    (":py:func:`f`", true),
    (":py:mod:`m`", true),
    (":py:func:`nowhere`", true),
    (":py:func:`!f`", false),
    (":option:`--a`", true),
    (":option:`--nowhere`", true),
    (":any:`setup`", true),
    (":any:`word`", true),
    (":any:`page`", true),
    (":any:`euler`", true),
    (":any:`f`", true),
    (":any:`nowhere`", true),
    (":any:`!setup`", false),
    (":doc:`page`", true),
    (":doc:`nowhere`", true),
    (":doc:`!page`", false),
    (":numref:`picture`", true),
    (":numref:`nowhere`", true),
    (":numref:`!picture`", false),
    // A section without a number is reported and shown unlinked.
    (":numref:`setup`", false),
    (":pep:`8`", true),
    (":cve:`2020-10735`", true),
    (":pep-reference:`8`", true),
    (":rfc-reference:`2822`", true),
    (":index:`a`", false),
    (":download:`a.txt`", true),
    (":download:`!a.txt`", false),
    (":entity:`REQ_1`", true),
    (":entity:`nowhere`", true),
    (":math:`x<a`", false),
    (":code:`<a >`", false),
    (":eq:`euler`", true),
    (":eq:`nowhere`", true),
    ("|linked|", true),
    ("|lost|", true),
    ("|unlinked|", false),
];

/// What [`SAMPLES`] refer to, below the paragraph holding one.
const DEFINITIONS: &str = "

.. __: https://e.example/anonymous

.. |linked| image:: a.png
   :target: https://e.example/a>b
.. |lost| image:: a.png
   :target: nowhere_
.. |unlinked| image:: a.png

.. _setup:

Set up
------

.. glossary::

   word
      Its meaning.

.. py:function:: f()

.. py:module:: m
   :synopsis: What it is.

.. option:: --a

.. math:: x
   :label: euler

.. _picture:

.. figure:: a.png

   A caption.

.. req:: Title
   :id: REQ_1
";

/// A schema with the entity type [`DEFINITIONS`] uses.
fn schema() -> EntitySchema {
    load_schema(
        r#"
        [[entity_type]]
        name = "req"
        argument = { fields = ["title"] }

          [[entity_type.attribute]]
          name = "title"
          type = "string"
        "#,
        &NoReservedNames,
    )
    .expect("the test schema should load")
}

/// `content` as the text of a link, itself in strong emphasis.
fn linked(content: Vec<InlineNode>) -> Vec<InlineNode> {
    vec![InlineNode::Hyperlink {
        text: vec![InlineNode::Strong(content)],
        target: HyperlinkTarget::uri(
            rinx_ast::LinkAddress::new("https://outer.example").expect("an address"),
        ),
        span: None,
    }]
}

/// `content` as the text of the Markdown link `[content](page.rst)`.
fn linked_to_the_page(content: Vec<InlineNode>) -> Vec<InlineNode> {
    vec![InlineNode::MarkdownLink(Box::new(MarkdownLink {
        text: vec![InlineNode::Strong(content)],
        target: MarkdownTarget::Document(FragmentedPath::new("page.rst")),
        title: None,
        span: None,
        classes: Vec::new(),
    }))]
}

/// The page a document renders as in a site of its own.
fn page(document: Document) -> String {
    let (schema, documents) = (schema(), [document]);
    let settings = IndexSettings::new("page");
    let index = build_project_index_reporting(&documents, &settings, &schema).index;
    let config = SiteConfig {
        numfig: true,
        ..SiteConfig::default()
    };
    rinx_renderer::render_with_assets(
        &documents[0],
        &index,
        "page.rst",
        &config,
        &EmbeddedAssets::new(),
        &schema,
        &EntityTemplates::new(),
    )
    .html
}

/// The first paragraph of `html`.
fn first_paragraph(html: &str) -> &str {
    html.split_once("</p>").expect("a paragraph").0
}

/// The links of `html`, or `None` when they are nested or not closed.
fn links(html: &str) -> Option<usize> {
    let (mut found, mut open) = (0, false);
    for tag in html.split('<').skip(1) {
        if tag.starts_with("a ") {
            if open {
                return None;
            }
            (found, open) = (found + 1, true);
        } else if tag.starts_with("/a>") {
            if !open {
                return None;
            }
            open = false;
        }
    }
    (!open).then_some(found)
}

#[test]
fn test_links_counts_them_and_finds_one_in_another() {
    // Given
    for (html, expected) in [
        (
            "<a href=\"#\">a</a> <abbr>b</abbr> <a id=\"c\"></a>",
            Some(2),
        ),
        ("text", Some(0)),
        ("<a href=\"#\"><b><a href=\"#\">a</a></b></a>", None),
        ("<a href=\"#\">a", None),
        ("a</a>", None),
    ] {
        // When / Then
        assert_eq!(links(html), expected, "{html}");
    }
}

#[test]
fn test_every_kind_of_inline_node_in_a_link_leaves_the_one_link() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);
    let mut kinds = BTreeSet::new();

    for (markup, is_link) in SAMPLES {
        // Given
        let source = format!("{markup}{DEFINITIONS}");
        let parse = || rinx_parser::parse("page.rst", &source, &ctx).document;
        let (alone, mut in_link) = (parse(), parse());
        let Node::Paragraph { content, .. } = &mut in_link.nodes[0] else {
            panic!("{markup}: a paragraph");
        };
        kinds.extend(inline_nodes(content).map(kind));
        *content = linked(std::mem::take(content));

        // When
        let (alone, in_link) = (page(alone), page(in_link));

        // Then
        let (alone, in_link) = (first_paragraph(&alone), first_paragraph(&in_link));
        assert_eq!(links(alone), Some(usize::from(*is_link)), "{alone}");
        let leads_nowhere = markup.contains("nowhere") || *markup == "|lost|";
        assert_eq!(alone.contains("broken-link"), leads_nowhere, "{alone}");
        assert_eq!(links(in_link), Some(1), "{in_link}");
        assert_eq!(in_link.contains("broken-link"), leads_nowhere, "{in_link}");
        assert!(
            in_link.contains("<a href=\"https://outer.example\"><strong>"),
            "{in_link}"
        );
    }

    // Then — all but those reStructuredText has no markup for or the parser
    // replaces, which `test_what_no_markup_gives_…` covers
    let missing: Vec<usize> = (0..KINDS).filter(|kind| !kinds.contains(kind)).collect();
    assert_eq!(missing, [18, 28, 30, 31, 32, 33, 34]);
}

/// Links as Markdown writes them, whether each is drawn as one, and whether it
/// leads nowhere.
const MARKDOWN_LINKS: &[(&str, bool, bool)] = &[
    ("[a *b*](#setup)", true, false),
    ("[](#setup)", true, false),
    ("[](#word)", true, false),
    ("[](#euler)", true, false),
    ("[](#f)", true, false),
    ("[](#genindex)", true, false),
    ("[](page.rst)", true, false),
    ("[](page.rst#set-up)", true, false),
    ("[a](path:a.txt)", true, false),
    ("[a](#nowhere)", true, true),
    ("[](nowhere.md)", true, true),
    ("[a](project:nowhere.md)", false, true),
    ("[a](inv:#nowhere)", false, true),
];

#[test]
fn test_a_markdown_link_in_a_link_leaves_the_outer_one() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);
    let parsed = |path: &str, text: &str| rinx_parser::parse(path, text, &ctx).document;

    for (markup, is_link, leads_nowhere) in MARKDOWN_LINKS {
        // Given
        let written = parsed("page.md", markup).nodes.remove(0);
        let Node::Paragraph { content, .. } = written else {
            panic!("{markup}: a paragraph");
        };
        let page_of = |content: Vec<InlineNode>| {
            let mut document = parsed("page.rst", &format!("x{DEFINITIONS}"));
            document.nodes[0] = Node::paragraph(content);
            page(document)
        };

        // When
        let alone = page_of(content.clone());
        let in_link = page_of(linked(content));

        // Then
        let (alone, in_link) = (first_paragraph(&alone), first_paragraph(&in_link));
        assert_eq!(links(alone), Some(usize::from(*is_link)), "{alone}");
        assert_eq!(alone.contains("broken-link"), *leads_nowhere, "{alone}");
        assert_eq!(links(in_link), Some(1), "{in_link}");
        assert_eq!(in_link.contains("broken-link"), *leads_nowhere, "{in_link}");
    }
}

#[test]
fn test_every_kind_of_inline_node_in_a_markdown_link_leaves_the_one_link() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);

    for (markup, _) in SAMPLES {
        // Given
        let source = format!("{markup}{DEFINITIONS}");
        let mut document = rinx_parser::parse("page.rst", &source, &ctx).document;
        let Node::Paragraph { content, .. } = &mut document.nodes[0] else {
            panic!("{markup}: a paragraph");
        };
        *content = linked_to_the_page(std::mem::take(content));

        // When
        let html = page(document);

        // Then
        let html = first_paragraph(&html);
        assert_eq!(links(html), Some(1), "{html}");
        assert!(
            html.contains("<a class=\"reference internal\" href=\"page.html\"><strong>"),
            "{html}"
        );
    }
}

/// The content of the one link of `paragraph`.
fn link_content(paragraph: &str) -> &str {
    let (_, link) = paragraph.split_once("<a ").expect("a link");
    let (_, content) = link.split_once('>').expect("the end of its tag");
    content.rsplit_once("</a>").expect("the end of the link").0
}

/// How often `document` reports a link in the label of a button.
fn nested_references(document: &Document) -> usize {
    let code = DiagnosticCode::ButtonLinkNestedReference;
    let reported = document.diagnostics.iter();
    reported.filter(|reported| reported.code == code).count()
}

#[test]
fn test_a_button_label_is_drawn_as_the_text_of_any_other_link() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);
    let parse = |source: &str| rinx_parser::parse("page.rst", source, &ctx).document;

    for (markup, is_link) in SAMPLES {
        // Given
        let button = format!(".. button-link:: https://outer.example\n\n   {markup}{DEFINITIONS}");
        let button = parse(&button);
        let mut in_link = parse(&format!("{markup}{DEFINITIONS}"));
        let Node::Paragraph { content, .. } = &mut in_link.nodes[0] else {
            panic!("{markup}: a paragraph");
        };
        *content = linked(std::mem::take(content));

        // When
        let reported = nested_references(&button);
        let (button, in_link) = (page(button), page(in_link));

        // Then
        let (button, in_link) = (first_paragraph(&button), first_paragraph(&in_link));
        assert_eq!(links(button), Some(1), "{button}");
        let label = link_content(button)
            .strip_prefix("<span>")
            .and_then(|label| label.strip_suffix("</span>"));
        let text = link_content(in_link)
            .strip_prefix("<strong>")
            .and_then(|text| text.strip_suffix("</strong>"));
        assert!(label.is_some(), "{button}");
        assert_eq!(label, text, "{markup}");
        // A `:numref:` to what has no number is known as unlinked only here.
        let expected = *is_link || *markup == ":numref:`setup`";
        assert_eq!(reported, usize::from(expected), "{markup}");
    }
}

#[test]
fn test_a_markdown_link_in_a_button_label_is_reported_and_nests_no_link() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);

    for (markup, _, leads_nowhere) in MARKDOWN_LINKS {
        // Given
        let source = format!(
            "```{{button-link}} https://outer.example\n**{markup}**\n```\n\n\
             ```{{eval-rst}}\n{DEFINITIONS}```\n"
        );

        // When
        let document = rinx_parser::parse("page.md", &source, &ctx).document;
        let reported = nested_references(&document);
        let html = page(document);

        // Then
        let html = first_paragraph(&html);
        assert_eq!(links(html), Some(1), "{html}");
        assert_eq!(reported, 1, "{markup}");
        if *leads_nowhere {
            assert!(html.contains("broken-link"), "{html}");
        }
    }
}

#[test]
fn test_a_heading_links_back_to_the_contents_unless_it_holds_a_link() {
    let schema = schema();
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);

    for (markup, is_link) in SAMPLES {
        // Given
        let title = format!("A {markup} title");
        let underline = "-".repeat(title.len());
        let source = format!("Top\n===\n\n.. contents::\n\n{title}\n{underline}{DEFINITIONS}");

        // When
        let html = page(rinx_parser::parse("page.rst", &source, &ctx).document);

        // Then
        let heading = html.split("<h2 ").nth(1).expect("a heading");
        let heading = heading.split_once("</h2>").expect("its end").0;
        assert_eq!(links(heading), Some(1), "{heading}");
        assert_eq!(heading.contains("toc-backref"), !is_link, "{heading}");
    }
}

#[test]
fn test_what_no_markup_gives_is_no_link_in_a_link_either() {
    // Given — none is in a document parsed from reStructuredText
    let content = vec![
        InlineNode::Span {
            content: vec![InlineNode::Text("s".to_string())],
            classes: vec!["c".to_string()],
        },
        InlineNode::SubstitutionReference {
            name: "a".to_string(),
            span: None,
        },
        InlineNode::RefusedRole {
            text: "b".to_string(),
            refusal: RoleRefusal::NumberReference(NumberReferenceRefusal::External),
            span: None,
        },
        InlineNode::RawHtml("<b>".to_string()),
        InlineNode::LineBreak,
        InlineNode::RawHtml("</b>".to_string()),
    ];
    let paragraph = Node::paragraph(linked(content));

    // When
    let html = page(Document::new("page.rst".to_string(), vec![paragraph]));

    // Then
    assert_eq!(links(&html), Some(1), "{html}");
    assert!(html.contains("<b><br />\n</b>"), "{html}");
}

/// Puts the content of every paragraph of `nodes` in a link.
fn link_paragraphs(nodes: &mut [Node]) {
    for node in nodes {
        if let Node::Paragraph { content, .. } = node {
            *content = linked(std::mem::take(content));
        }
        for_each_child_mut(node, &mut |child| {
            if let ChildMut::Nodes(children) = child {
                link_paragraphs(children);
            }
        });
    }
}

#[test]
fn test_every_paragraph_of_the_documentation_put_in_a_link_nests_none() {
    // Given
    let mut documents: Vec<Document> = corpus(&repository_root())
        .iter()
        .map(|path| parse_from_disk(path).document)
        .collect();
    let settings = IndexSettings::new("index");
    let index =
        build_project_index_reporting(&documents, &settings, &EntitySchema::default()).index;

    for document in &mut documents {
        // When
        let mut paragraphs = Vec::new();
        link_paragraphs(&mut document.nodes);
        collect_paragraphs(&document.nodes, &mut paragraphs);
        document.nodes = paragraphs;
        let html = rinx_renderer::render(document, &index, &document.path).html;

        // Then
        for paragraph in html.split("</p>") {
            let count = links(paragraph);
            assert!(count.is_some_and(|count| count <= 1), "{paragraph}");
        }
    }
}

/// Adds every paragraph below `nodes` to `found`, without what is around it:
/// a heading or a button writes links of its own.
fn collect_paragraphs(nodes: &[Node], found: &mut Vec<Node>) {
    rinx_ast::walk_nodes(nodes, &mut |node| {
        if matches!(node, Node::Paragraph { .. }) {
            found.push(node.clone());
        }
    });
}
