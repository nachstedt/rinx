//! Inline markup in the title of an admonition, a table or a
//! `.. contents::` and in the caption of a code block or a diagram, end to
//! end: docutils, Sphinx and sphinxcontrib-plantuml parse each as inline
//! text, so everything a paragraph's markup does works there too.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser as parser;
use rinx_renderer as renderer;
use rinx_renderer::EntityTemplates;
use rinx_renderer::config::SiteConfig;

/// Every construct whose title is inline text, titled `title`, with the name
/// of the construct.
fn titled(title: &str) -> [(&'static str, String); 12] {
    [
        (
            "admonition",
            format!(".. admonition:: {title}\n\n   Body.\n"),
        ),
        (
            "collapsible admonition",
            format!(".. admonition:: {title}\n   :collapsible:\n\n   Body.\n"),
        ),
        ("dropdown", format!(".. dropdown:: {title}\n\n   Body.\n")),
        (
            "rst-example",
            format!(".. rst-example:: {title}\n\n   Body.\n"),
        ),
        (
            "markup-example",
            format!(
                ".. markup-example:: {title}\n\n   .. rst-example::\n\n      Body.\n\n   .. myst-example::\n\n      Body.\n"
            ),
        ),
        ("rubric", format!(".. rubric:: {title}\n")),
        (
            "table",
            format!(".. table:: {title}\n\n   == ==\n   a  b\n   == ==\n"),
        ),
        (
            "list-table",
            format!(".. list-table:: {title}\n\n   * - a\n     - b\n"),
        ),
        ("csv-table", format!(".. csv-table:: {title}\n\n   a, b\n")),
        (
            "code-block",
            format!(".. code-block:: python\n   :caption: {title}\n\n   x = 1\n"),
        ),
        (
            "uml",
            format!(".. uml::\n   :caption: {title}\n\n   A -> B\n"),
        ),
        ("contents", format!(".. contents:: {title}\n")),
    ]
}

/// `construct` in a document with a section and, below it, `below`.
fn page(construct: &str, below: &str) -> String {
    format!("Page\n====\n\n{construct}\nSection\n-------\n\n{below}\n")
}

/// The page of `input` with `numfig` on.
fn render(input: &str) -> renderer::RenderOutput {
    let schema = EntitySchema::empty();
    let ast = parser::parse("page.rst", input, &parser::ParseCtx::default()).document;
    let index = analyzer::build_project_index(std::slice::from_ref(&ast), "page.rst", &schema);
    renderer::render_with_assets(
        &ast,
        &index,
        &ast.path,
        &SiteConfig {
            numfig: true,
            ..SiteConfig::default()
        },
        &renderer::EmbeddedAssets::new(),
        &schema,
        &EntityTemplates::new(),
    )
}

#[test]
fn test_markup_in_a_title_is_rendered() {
    for (construct, source) in titled("A *b* ``c`` & |d|") {
        // Given
        let input = page(&source, ".. |d| replace:: **D**");

        // When
        let html = render(&input).html;

        // Then
        assert!(html.contains("A <em>b</em> "), "{construct}: {html}");
        assert!(
            html.contains(" &amp; <strong>D</strong>"),
            "{construct}: {html}"
        );
    }
}

#[test]
fn test_an_anonymous_reference_in_a_title_takes_its_target() {
    for (construct, source) in titled("Read `the guide`__") {
        // Given
        let input = page(
            &source,
            "See `the reference`__.\n\n__ https://guide.example\n__ https://reference.example",
        );

        // When
        let output = render(&input);

        // Then
        for link in [
            "<a href=\"https://guide.example\">the guide</a>",
            "<a href=\"https://reference.example\">the reference</a>",
        ] {
            assert!(output.html.contains(link), "{construct}: {}", output.html);
        }
        assert!(output.broken_links.is_empty(), "{construct}");
    }
}

#[test]
fn test_a_broken_reference_in_a_title_is_reported_where_it_is_written() {
    for (construct, source) in titled("Read :ref:`gone`") {
        // Given
        let input = page(&source, "Text.");
        let (line, column) = input
            .lines()
            .zip(1_u32..)
            .find_map(|(text, line)| Some((line, text.find(":ref:")? + 1)))
            .unwrap();

        // When
        let output = render(&input);

        // Then
        let [broken] = &output.broken_links[..] else {
            panic!("{construct}: {:?}", output.broken_links);
        };
        let start = broken.span.expect("a position").start;
        assert_eq!(
            (start.line, start.column as usize),
            (line, column),
            "{construct}"
        );
    }
}

#[test]
fn test_an_unclosed_start_string_in_a_title_is_reported() {
    for (construct, source) in titled("An *unclosed title") {
        // Given / When
        let parsed = parser::parse(
            "page.rst",
            &page(&source, "Text."),
            &parser::ParseCtx::default(),
        );

        // Then
        let codes: Vec<&str> = parsed
            .document
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect();
        assert_eq!(codes, ["emphasis.unclosed"], "{construct}");
        assert!(parsed.document.diagnostics[0].span.is_some(), "{construct}");
    }
}

#[test]
fn test_an_index_entry_in_a_title_links_to_the_title() {
    for (construct, source) in titled("About a :index:`word`") {
        // Given
        let ast = parser::parse(
            "page.rst",
            &page(&source, "Text."),
            &parser::ParseCtx::default(),
        )
        .document;

        // When
        let index = analyzer::build_project_index(
            std::slice::from_ref(&ast),
            "page.rst",
            &EntitySchema::empty(),
        );

        // Then
        let [entry] = &index.genindex_entries[..] else {
            panic!("{construct}: {:?}", index.genindex_entries);
        };
        assert_eq!(entry.primary, "word", "{construct}");
        let html = renderer::render(&ast, &index, &ast.path).html;
        let anchor = format!("id=\"{}\"", entry.anchor);
        assert!(html.contains(&anchor), "{construct}: {html}");
    }
}

#[test]
fn test_a_reference_to_a_titled_element_shows_the_title_without_markup() {
    for (construct, source) in titled("The *big* one") {
        if !matches!(
            construct,
            "table" | "list-table" | "csv-table" | "code-block"
        ) {
            continue;
        }
        // Given
        let input = page(
            &format!(".. _spot:\n\n{source}"),
            "See :ref:`spot` and :numref:`no. {number}, {name} <spot>`.",
        );

        // When
        let html = render(&input).html;

        // Then
        assert!(html.contains(">The big one<"), "{construct}: {html}");
        assert!(html.contains("no. 1, The big one"), "{construct}: {html}");
        assert!(html.contains("The <em>big</em> one"), "{construct}: {html}");
    }
}

#[test]
fn test_the_caption_of_a_templated_diagram_stays_text() {
    // Given — sphinx-needs shows its captions as text
    let input = ".. entity-diagram::\n   :caption: A *b* -- c\n\n   A -> B\n";

    // When
    let html = render(input).html;

    // Then
    assert!(
        html.contains("<p class=\"caption\">A *b* -- c</p>"),
        "{html}"
    );
}
