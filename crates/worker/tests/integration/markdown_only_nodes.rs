//! What Markdown can write and reStructuredText cannot, from the `.ast` to the
//! page: raw HTML, hard line breaks, links that name nothing, titles of links
//! and images, aligned cells, blocks in a `<div>`, struck text, classes,
//! tasks and terms with several definitions. The documents are made by hand.

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::{
    AdvisoryTitle, AssetUri, Checkbox, Contents, DefinitionListItem, Directive, Document,
    Enumerator, EnumeratorFormat, HyperlinkTarget, ImageOptions, InlineNode, LinkAddress,
    LinkAttributes, ListItem, Node, TableAlign, TableCell, TableRow, TargetName, explicit_targets,
};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;

fn text(value: &str) -> InlineNode {
    InlineNode::Text(value.to_string())
}

fn raw(html: &str) -> InlineNode {
    InlineNode::RawHtml(html.to_string())
}

/// `[text](uri "title")`.
fn link(text: Vec<InlineNode>, uri: &str, title: Option<&str>) -> InlineNode {
    InlineNode::Hyperlink {
        text,
        target: HyperlinkTarget::Uri {
            uri: LinkAddress::new(uri).expect("an address"),
            title: title.and_then(AdvisoryTitle::new),
            attributes: None,
        },
        span: None,
    }
}

fn heading(level: u8, text: Vec<InlineNode>) -> Node {
    Node::Heading {
        slug: None,
        level,
        name: None,
        text,
        block: None,
        classes: Vec::new(),
    }
}

fn raw_block(html: &str) -> Node {
    Node::RawHtml {
        html: html.to_string(),
        block: None,
    }
}

/// The document `page.md` of `nodes`, written to an `.ast` and read back.
fn read_back(nodes: Vec<Node>) -> Document {
    let document = Document::new("page.md".to_string(), nodes);
    let json = serde_json::to_string(&document).expect("the document serializes");
    let read: Document = serde_json::from_str(&json).expect("the `.ast` deserializes");
    assert_eq!(read, document);
    read
}

fn index_of(document: &Document) -> ProjectIndex {
    let documents = std::slice::from_ref(document);
    let settings = IndexSettings::new("page");
    let built = build_project_index_reporting(documents, &settings, &EntitySchema::default());
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built.index
}

/// The body of the page `nodes` are, which nothing is reported about.
fn page(nodes: Vec<Node>) -> String {
    let document = read_back(nodes);
    let output = rinx_renderer::render(&document, &index_of(&document), "page.md");
    assert_eq!(output.broken_links, []);
    output.html
}

#[test]
fn test_raw_html_goes_to_the_page_as_written_and_may_stand_around_blocks() {
    // Given
    let nodes = vec![
        raw_block("<div class=\"a & b\">\n<!-- *c* -->"),
        Node::paragraph(vec![
            text("a < "),
            raw("<b\nid=\"x\">"),
            InlineNode::Emphasis(vec![text("b")]),
            raw("</b>"),
        ]),
        raw_block("</div>"),
    ];

    // When
    let html = page(nodes);

    // Then
    assert_eq!(
        html,
        "<div class=\"a & b\">\n<!-- *c* -->\n\
         <p>a &lt; <b\nid=\"x\"><em>b</em></b></p>\n\
         </div>\n"
    );
}

#[test]
fn test_a_line_break_is_drawn_and_is_a_space_in_plain_text() {
    // Given
    let broken = || vec![text("one"), InlineNode::LineBreak, text("two")];

    // When
    let document = read_back(vec![heading(1, broken()), Node::paragraph(broken())]);
    let index = index_of(&document);
    let html = rinx_renderer::render(&document, &index, "page.md").html;

    // Then
    assert!(
        html.contains("<h1 id=\"one-two\">one<br />\ntwo</h1>"),
        "{html}"
    );
    assert!(html.contains("<p>one<br />\ntwo</p>"), "{html}");
    assert_eq!(index.document_title("page.md"), Some("one two"));
}

#[test]
fn test_raw_html_in_a_title_is_on_the_page_and_in_no_other_text() {
    // Given
    let marked = |word: &str| vec![raw("<u>"), text(word), raw("</u>"), raw("<!-- c -->")];
    let two_lines = vec![text("One"), raw("<br>"), text("Two")];
    let document = read_back(vec![
        heading(1, marked("Guide")),
        Node::directive(Directive::Contents(Contents::default())),
        heading(2, marked("Setup")),
        heading(2, two_lines),
    ]);

    // When
    let index = index_of(&document);
    let html = rinx_renderer::render(&document, &index, "page.md").html;

    // Then — the ids, the navigation, the index and the contents have the text
    assert_eq!(rinx_renderer::page_title(&document), "Guide");
    assert_eq!(index.document_title("page.md"), Some("Guide"));
    let sections = &index.document_outlines["page.md"].sections;
    assert_eq!(
        (sections[0].title.as_str(), sections[0].id.as_str()),
        ("Setup", "setup")
    );
    assert_eq!(sections[1].title, "One Two");
    assert!(html.contains("href=\"#setup\">Setup</a>"), "{html}");
    assert!(
        html.contains(
            "<h2 id=\"setup\"><a class=\"toc-backref\" href=\"#toc-entry-1\">\
             <u>Setup</u><!-- c --></a></h2>"
        ),
        "{html}"
    );
}

#[test]
fn test_a_link_in_raw_html_stays_one_and_gets_none_of_the_page_s_around_it() {
    // Given
    let own = || vec![raw("<a href=\"x\">"), text("in"), raw("</a>")];

    // When
    let html = page(vec![
        Node::directive(Directive::Contents(Contents::default())),
        heading(1, own()),
        Node::paragraph(vec![link(own(), "y", None)]),
    ]);

    // Then — in the author's own link it is the author's to answer for
    assert!(
        html.contains("<h1 id=\"in\"><a href=\"x\">in</a></h1>"),
        "{html}"
    );
    assert!(
        html.contains("<p><a href=\"y\"><a href=\"x\">in</a></a></p>"),
        "{html}"
    );
}

#[test]
fn test_links_with_one_text_and_two_destinations_name_nothing() {
    // Given
    let document = read_back(vec![Node::paragraph(vec![
        link(vec![text("here")], "a.html", Some("A \"title\"")),
        link(vec![text("here")], "b.html", None),
    ])]);

    // When
    let html = rinx_renderer::render(&document, &index_of(&document), "page.md").html;

    // Then
    assert_eq!(explicit_targets(&document.nodes), []);
    assert_eq!(
        html,
        "<p><a href=\"a.html\" title=\"A &quot;title&quot;\">here</a>\
         <a href=\"b.html\">here</a></p>\n"
    );
}

#[test]
fn test_an_image_in_a_text_shows_its_title_and_is_to_be_declared() {
    // Given
    let mut image = ImageOptions::new(AssetUri::new("a.png"));
    image.alt = Some(String::new());
    image.title = AdvisoryTitle::new("<A>");
    let document = read_back(vec![Node::paragraph(vec![link(
        vec![InlineNode::InlineImage(Box::new(image))],
        "b.html",
        None,
    )])]);

    // When
    let html = rinx_renderer::render(&document, &index_of(&document), "page.md").html;
    let required = rinx_analyzer::required_declarations(&document);

    // Then
    assert_eq!(
        html,
        "<p><a href=\"b.html\">\
         <img src=\"_images/a.png\" alt=\"\" title=\"&lt;A&gt;\" /></a></p>\n"
    );
    assert!(
        required
            .images
            .iter()
            .map(|path| path.to_str())
            .eq([Some("a.png")])
    );
}

#[test]
fn test_a_container_shows_its_blocks_and_defines_what_they_do() {
    // Given
    let container = Node::directive(Directive::Container {
        classes: vec!["a".to_string()],
        body: vec![
            Node::Target {
                name: TargetName::new("b").into(),
                destination: None,
                block: None,
            },
            Node::paragraph(vec![text("In it.")]),
        ],
    });

    // When
    let document = read_back(vec![container]);
    let html = rinx_renderer::render(&document, &index_of(&document), "page.md").html;

    // Then
    assert_eq!(explicit_targets(&document.nodes).len(), 1);
    assert_eq!(
        html,
        "<div class=\"a docutils\">\n<a id=\"b\"></a>\n<p>In it.</p>\n</div>\n"
    );
}

#[test]
fn test_struck_text_is_text_everywhere_but_on_the_page() {
    // Given
    let struck = InlineNode::Strikethrough(vec![text("old"), InlineNode::LineBreak, text("way")]);

    // When
    let document = read_back(vec![heading(1, vec![text("The "), struck])]);
    let index = index_of(&document);
    let html = rinx_renderer::render(&document, &index, "page.md").html;

    // Then
    assert!(html.contains("The <s>old<br />\nway</s></h1>"), "{html}");
    assert_eq!(index.document_title("page.md"), Some("The old way"));
}

#[test]
fn test_classes_and_attributes_are_on_the_page_and_in_no_other_text() {
    // Given
    let span = InlineNode::Span {
        content: vec![text("a "), InlineNode::Emphasis(vec![text("b")])],
        classes: vec!["c".to_string(), "\"d\"".to_string()],
    };
    let link = InlineNode::Hyperlink {
        text: vec![text("e")],
        target: HyperlinkTarget::Uri {
            uri: LinkAddress::new("/f").expect("an address"),
            title: None,
            attributes: LinkAttributes {
                classes: vec!["g".to_string()],
                target: Some("_blank".to_string()),
                rel: Some("noopener".to_string()),
            }
            .boxed(),
        },
        span: None,
    };

    // When
    let document = read_back(vec![heading(1, vec![span, text(" "), link])]);
    let index = index_of(&document);
    let html = rinx_renderer::render(&document, &index, "page.md").html;

    // Then
    assert_eq!(
        html,
        "<h1 id=\"a-b-e\"><span class=\"c &quot;d&quot;\">a <em>b</em></span> \
         <a class=\"g\" href=\"/f\" target=\"_blank\" rel=\"noopener\">e</a></h1>\n"
    );
    assert_eq!(index.document_title("page.md"), Some("a b e"));
}

#[test]
fn test_tasks_and_further_definitions_define_what_they_hold() {
    // Given
    let target = |name| Node::Target {
        name: TargetName::new(name).into(),
        destination: None,
        block: None,
    };
    let checkbox = Checkbox {
        is_checked: true,
        is_enabled: false,
    };
    let list = Node::BulletList {
        bullet: '-',
        items: vec![ListItem {
            checkbox: Some(checkbox),
            nodes: vec![Node::paragraph(vec![text("Done.")]), target("a")],
            block: None,
        }],
        classes: Vec::new(),
    };
    let terms = Node::DefinitionList {
        classes: vec!["myst".to_string()],
        items: vec![DefinitionListItem {
            term: vec![text("Term")],
            definition: vec![target("b")],
            further_definitions: vec![vec![target("c")], vec![target("d")]],
            block: None,
        }],
    };

    // When
    let document = read_back(vec![list, terms]);
    let html = rinx_renderer::render(&document, &index_of(&document), "page.md").html;

    // Then
    assert_eq!(explicit_targets(&document.nodes).len(), 4);
    let named = "type=\"checkbox\"><span id=\"task-label-1\">Done.</span></p>";
    assert!(html.contains(named), "{html}");
    assert!(html.contains("<dl class=\"myst\">"), "{html}");
    for name in ["a", "b", "c", "d"] {
        assert!(html.contains(&format!("<a id=\"{name}\">")), "{html}");
    }
}

#[test]
fn test_the_cells_of_an_aligned_column_carry_its_side() {
    // Given
    let row = |values: [&str; 3]| TableRow {
        cells: values
            .into_iter()
            .zip([None, Some(TableAlign::Center), Some(TableAlign::Right)])
            .map(|(value, align)| TableCell {
                colspan: 1,
                rowspan: 1,
                align,
                content: vec![Node::paragraph(vec![text(value)])],
            })
            .collect(),
    };

    // When
    let html = page(vec![Node::Table {
        header_rows: vec![row(["a", "b", "c"])],
        body_rows: vec![row(["1", "2", "3"])],
        block: None,
        classes: Vec::new(),
    }]);

    // Then
    assert!(
        html.contains(
            "<th><p>a</p>\n</th>\n<th class=\"text-center\"><p>b</p>\n</th>\n\
             <th class=\"text-right\"><p>c</p>\n</th>"
        ),
        "{html}"
    );
    assert!(html.contains("<td class=\"text-right\"><p>3</p>"), "{html}");
}

#[test]
fn test_blocks_have_their_classes_on_the_element_itself() {
    // Given
    let paragraph = || Node::paragraph(vec![text("t")]);
    let item = || ListItem {
        checkbox: None,
        nodes: vec![paragraph()],
        block: None,
    };
    let classes = || vec!["a".to_string(), "b\"<".to_string()];
    let mut nodes = vec![
        heading(1, vec![text("H")]),
        paragraph(),
        Node::BlockQuote {
            content: vec![paragraph()],
            attribution: None,
            block: None,
            classes: Vec::new(),
        },
        Node::BulletList {
            bullet: '-',
            items: vec![item()],
            classes: Vec::new(),
        },
        Node::EnumeratedList {
            start: Enumerator::arabic(EnumeratorFormat::Period, 1),
            items: vec![item()],
            classes: Vec::new(),
        },
        Node::Table {
            header_rows: Vec::new(),
            body_rows: Vec::new(),
            block: None,
            classes: Vec::new(),
        },
    ];
    let plain = page(nodes.clone());
    for node in &mut nodes {
        if let Node::Heading { classes: own, .. }
        | Node::Paragraph { classes: own, .. }
        | Node::BlockQuote { classes: own, .. }
        | Node::BulletList { classes: own, .. }
        | Node::EnumeratedList { classes: own, .. }
        | Node::Table { classes: own, .. } = node
        {
            *own = classes();
        }
    }

    // When
    let html = page(nodes);

    // Then
    for tag in [
        "<h1 class=\"a b&quot;&lt;\" id=\"h\">",
        "\n<p class=\"a b&quot;&lt;\">",
        "<blockquote class=\"a b&quot;&lt;\">\n<p>",
        "<ul class=\"a b&quot;&lt;\">",
        "<ol class=\"arabic period a b&quot;&lt;\">",
        "<table class=\"a b&quot;&lt;\">",
    ] {
        assert!(html.contains(tag), "{tag}: {html}");
    }
    let without = html
        .replace(" a b&quot;&lt;", "")
        .replace(" class=\"a b&quot;&lt;\"", "");
    assert_eq!(without, plain);
}
