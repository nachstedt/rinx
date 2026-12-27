//! A page or a section whose title shows no text, end to end: every link to it
//! has a text all the same.

use rinx_analyzer as analyzer;
use rinx_ast::Document;
use rinx_entity::EntitySchema;
use rinx_parser::{self as parser, ParseCtx};
use rinx_renderer as renderer;
use rinx_renderer::config::{SiteConfig, SiteLanguage};

const LOGO: &str = ".. |logo| image:: logo.svg\n   :alt:\n\n";

/// Prints the text of everything that leads to another page or a section.
const TEMPLATE: &str = "<title>{{ page_title }}</title>\
    {% if prev %}<a href=\"{{ prev.href }}\">{{ prev.title }}</a>{% endif %}\
    {% if next %}<a href=\"{{ next.href }}\">{{ next.title }}</a>{% endif %}\
    {% for group in nav_groups %}{% for entry in group.entries recursive %}\
    <a href=\"{{ entry.href }}\">{{ entry.title }}</a>{{ loop(entry.children) }}\
    {% endfor %}{% endfor %}{{ body }}";

/// The site of a front page listing `guide/rst` and `guide/md`, whose titles and
/// sections show only a picture without a description.
fn site() -> Vec<Document> {
    let index = "\
Home
====

.. toctree::

   guide/rst
   guide/md

:doc:`guide/rst` :doc:`guide/md` :any:`guide/md`
:ref:`RST Top` :ref:`MD Top` :ref:`RST Part` :ref:`MD Part` :ref:`Alias`
:any:`RST Top` :ref:`RST Fig`
";
    let rst = format!(
        "{LOGO}.. _RST Top:\n\n|logo|\n======\n\n.. contents::\n\n\
         .. _RST Part:\n\n|logo|\n------\n\n.. _Alias: `RST Part`_\n\n\
         .. _RST Fig:\n\n.. figure:: logo.svg\n\n   |logo|\n"
    );
    let markdown = "(MD Top)=\n# <img src=\"logo.svg\">\n\n```{contents}\n```\n\n\
                    (MD Part)=\n## ![](logo.svg)\n\nText. [](#MD%20Part)\n";
    [
        ("index.rst", index),
        ("guide/rst.rst", &rst),
        ("guide/md.md", markdown),
    ]
    .into_iter()
    .map(|(path, source)| parser::parse(path, source, &ParseCtx::default()).document)
    .collect()
}

/// The page of each document of [`site`].
fn pages() -> Vec<String> {
    let documents = site();
    let index = analyzer::build_project_index(&documents, "index.rst", &EntitySchema::empty());
    documents
        .iter()
        .map(|document| {
            let doc_path = rinx_ast::SourceFormat::docname(&document.path);
            let output = renderer::render(document, &index, doc_path);
            renderer::render_document_page(
                &output,
                document,
                &index,
                doc_path,
                &SiteConfig::default(),
                TEMPLATE,
                "rinx.css",
            )
            .expect("a page")
        })
        .collect()
}

/// The links of `page` that show neither a text nor a picture.
fn empty_links(page: &str) -> Vec<&str> {
    page.split("<a ")
        .skip(1)
        .filter(|link| link.contains("href="))
        .filter_map(|link| link.split_once("</a>").map(|(link, _)| link))
        .filter(|link| {
            let shown = link.split('<').enumerate().any(|(i, part)| {
                let text = part.split_once('>').map_or("", |(_, text)| text);
                !text.trim().is_empty() || (i > 0 && part.starts_with("img"))
            });
            !shown
        })
        .collect()
}

#[test]
fn test_no_link_to_a_title_without_text_is_empty() {
    for page in pages() {
        // When / Then
        assert_eq!(empty_links(&page), [""; 0], "{page}");
    }
}

#[test]
fn test_a_page_whose_title_shows_no_text_goes_by_its_name() {
    // When
    let pages = pages();

    // Then
    for (page, name) in pages[1..].iter().zip(["guide/rst", "guide/md"]) {
        let title = page.replace("&#x2f;", "/");
        assert!(title.contains(&format!("<title>{name}</title>")), "{page}");
        let link = format!("<a class=\"reference internal\" href=\"{name}.html\">");
        let shown = format!("{link}<span class=\"doc\">{name}</span></a>");
        assert!(pages[0].contains(&shown), "{}", pages[0]);
    }
    for label in [
        "RST Top", "MD Top", "RST Part", "MD Part", "Alias", "RST Fig",
    ] {
        assert!(
            pages[0].contains(&format!("\">{label}</a>")),
            "{}",
            pages[0]
        );
    }
}

#[test]
fn test_the_search_finds_a_page_whose_title_shows_no_text_by_its_name() {
    // Given
    let documents = site();
    let index = analyzer::build_project_index(&documents, "index.rst", &EntitySchema::empty());
    let output = renderer::render(&documents[2], &index, "guide/md");

    // When
    let page = renderer::render_search_document(&output, &documents[2], &SiteLanguage::default());

    // Then
    let title = "<title data-pagefind-meta=\"title\">guide/md</title>";
    assert!(page.contains(title), "{page}");
}
