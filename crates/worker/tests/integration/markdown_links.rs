//! Links in Markdown, from the text to the page: what each destination leads
//! to, what it shows and what is reported.
//!
//! The cases of `MyST-Parser`'s `sphinx_link_resolution.md`,
//! `docutil_link_resolution.md` and `test_sphinx/sourcedirs/references` are
//! among them, whose nodes have the ids and texts expected here.

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::{Document, SourceFormat, inline_plain_text};
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, load_parser_config};
use rinx_renderer::BrokenLink;

/// The site of `documents`, each a path and its text, which serves `files` for
/// download. Headings have slugs down to the level `anchors`.
struct Site<'a> {
    documents: &'a [(&'a str, &'a str)],
    files: &'a [&'a str],
    anchors: u8,
}

impl Site<'_> {
    /// The page of the first document, and its broken links.
    fn first_page(&self) -> (String, Vec<BrokenLink>) {
        let config = format!("[myst]\nheading_anchors = {}\n", self.anchors);
        let config = load_parser_config(&config).expect("valid");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let documents: Vec<Document> = self
            .documents
            .iter()
            .map(|(path, text)| {
                // As the phases hand it on.
                let parsed = rinx_parser::parse(path, text, &ctx).document;
                let ast = serde_json::to_string(&parsed).expect("the document serializes");
                serde_json::from_str(&ast).expect("the `.ast` deserializes")
            })
            .collect();
        let settings = IndexSettings::new("index");
        let mut built =
            build_project_index_reporting(&documents, &settings, &EntitySchema::default());
        built.link_files(|path| self.files.contains(&path));
        // The site rule names a page by its path without the suffix.
        let page = SourceFormat::docname(&documents[0].path);
        let output = rinx_renderer::render(&documents[0], &built.index, page);
        (output.html, output.broken_links)
    }
}

/// Each `<a>` of `html` with an address: that, and its text.
fn links(html: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for part in html.split("<a ").skip(1) {
        let (tag, rest) = part.split_once('>').expect("the end of the tag");
        let Some((_, address)) = tag.split_once("href=\"") else {
            continue;
        };
        let address = address.split('"').next().unwrap_or_default();
        let inner = rest.split("</a>").next().unwrap_or_default();
        let text: String = inner
            .split('<')
            .enumerate()
            .map(|(index, piece)| match index {
                0 => piece,
                _ => piece.split_once('>').map_or("", |(_, text)| text),
            })
            .collect();
        found.push((address.to_string(), text));
    }
    found
}

/// Checks that `source` as `index.md`, in the site of `others` and `files`, has
/// the links `expected`, and that the names in `broken` are reported.
fn assert_links(
    source: &str,
    anchors: u8,
    others: &[(&str, &str)],
    files: &[&str],
    expected: &[(&str, &str)],
    broken: &[&str],
) {
    // Given
    let documents: Vec<_> = std::iter::once(("index.md", source))
        .chain(others.iter().copied())
        .collect();
    let site = Site {
        documents: &documents,
        files,
        anchors,
    };

    // When
    let (html, reported) = site.first_page();

    // Then
    let links = links(&html);
    let links: Vec<(&str, &str)> = links
        .iter()
        .map(|(address, text)| (address.as_str(), text.as_str()))
        .collect();
    assert_eq!(links, expected, "{source}");
    let reported: Vec<_> = reported.iter().map(|link| link.target.as_str()).collect();
    assert_eq!(reported, broken, "{source}");
}

#[test]
fn test_links_reads_the_address_and_the_text() {
    // Given
    let html = "<a id=\"x\"></a><a class=\"y\" href=\"#x\">a <b>c</b></a>";

    // When / Then
    assert_eq!(links(html), [("#x".to_string(), "a c".to_string())]);
}

#[test]
fn test_an_address_is_linked_as_written() {
    assert_links(
        "[alt2](https://www.google.com)\n[](https://www.google.com)\n<https://www.google.com>\n\
         <https://example.com?foo=bar&a=1>\n",
        0,
        &[],
        &[],
        &[
            ("https://www.google.com", "alt2"),
            ("https://www.google.com", ""),
            ("https://www.google.com", "https://www.google.com"),
            (
                "https://example.com?foo=bar&amp;a=1",
                "https://example.com?foo=bar&amp;a=1",
            ),
        ],
        &[],
    );
}

#[test]
fn test_a_name_nothing_has_is_reported_and_linked_as_written() {
    assert_links(
        "[](#test)\n<project:#test>\n[explicit](#test)\n[](<#name with spaces>)\n",
        0,
        &[],
        &[],
        &[
            ("#test", "#test"),
            ("#test", "#test"),
            ("#test", "explicit"),
            ("#name%20with%20spaces", "#name with spaces"),
        ],
        &["#test", "#test", "#test", "#name with spaces"],
    );
}

#[test]
fn test_a_name_leads_to_a_slug_or_a_label_of_the_page() {
    // Implicit anchors
    assert_links(
        "# Title\n# Longer title with **nested** (syntax)\n## Non-anchor heading\n\n\
         [](#title)\n<project:#longer-title-with-nested-syntax>\n[explicit](#title)\n",
        1,
        &[],
        &[],
        &[
            ("#title", "Title"),
            (
                "#longer-title-with-nested-syntax",
                "Longer title with nested (syntax)",
            ),
            ("#title", "explicit"),
        ],
        &[],
    );
    // An explicit target
    assert_links(
        "(target)=\n# Test\n\n[](#target)\n<project:#target>\n[explicit](#target)\n",
        0,
        &[],
        &[],
        &[
            ("#target", "Test"),
            ("#target", "Test"),
            ("#target", "explicit"),
        ],
        &[],
    );
    // One of nothing with a title
    assert_links(
        "(name with spaces)=\nParagraph\n\n[](<#name with spaces>)\n",
        0,
        &[],
        &[],
        &[("#name-with-spaces", "#name with spaces")],
        &[],
    );
    // A table
    assert_links(
        "```{table} caption\n:name: table\na  | b\n-- | --\nc  | d\n```\n\n\
         [](#table)\n<project:#table>\n[explicit](#table)\n",
        0,
        &[],
        &[],
        &[
            ("#table", "caption"),
            ("#table", "caption"),
            ("#table", "explicit"),
        ],
        &[],
    );
}

#[test]
fn test_an_explicit_target_comes_before_a_slug_of_its_name() {
    // Given — the label takes a number, as the first heading has its id
    let site = Site {
        documents: &[("index.md", "# Test\n\n(test)=\n## Other\n\n[](#test)\n")],
        files: &[],
        anchors: 1,
    };

    // When
    let (html, broken) = site.first_page();

    // Then
    let (address, text) = links(&html).pop().expect("a link");
    assert_eq!(text, "Other");
    let id = address.strip_prefix('#').expect("a place on the page");
    let heading = html.split("<h2").nth(1).expect("the second heading");
    assert!(
        html.contains(&format!("id=\"{id}\"")) && !html.contains(&format!("<h1 id=\"{id}\"")),
        "{html}"
    );
    assert!(heading.contains("Other"));
    assert_eq!(broken, []);
}

#[test]
fn test_a_path_leads_to_a_file_or_a_document() {
    assert_links(
        "[](test.txt)\n<path:./test.txt>\n[relative to source dir](/test.txt)\n",
        0,
        &[],
        &["test.txt"],
        &[
            ("_downloads/test.txt", "test.txt"),
            ("_downloads/test.txt", "./test.txt"),
            ("_downloads/test.txt", "relative to source dir"),
        ],
        &[],
    );
    assert_links(
        "[](other.rst)\n<project:other.rst>\n[relative to source dir](/other.rst)\n",
        0,
        &[("other.rst", ":orphan:\n\nTest\n====\n")],
        &[],
        &[
            ("other.html", "Test"),
            ("other.html", "Test"),
            ("other.html", "relative to source dir"),
        ],
        &[],
    );
}

#[test]
fn test_the_references_project_has_the_links_of_myst_parser() {
    let index = "(title)=\n\n# Title with **nested**\n\n[](title)\n\n[plain text](title)\n\n\
        [nested *syntax*](title)\n\n[](index.md)\n\n[nested *syntax*](index.md)\n\n\
        [download **link**](file_link.txt)\n\n[](subfolder/file_link2.txt)\n\n\
        ```{eval-rst}\n.. _insidecodeblock:\n\nI am inside the eval-rst fence\n```\n\n\
        I am outside the [fence](insidecodeblock)\n\n## Title *anchors*\n\n\
        [](#title-anchors)\n\n<project:#title-anchors>\n\n[](./other.md#title-anchors)\n\n\
        [](other.md#title-anchors)\n\n[](subfolder/other2.md#title-anchors)\n\n\
        Unknown [](#unknown)\n\nUnknown explicit [**hallo**](#unknown)\n\n\
        # Image in title ![badge](https://shields.io/or/something.svg)\n\n\
        [link up](#image-in-title-)\n";
    assert_links(
        index,
        3,
        &[
            ("other.md", "# Title *anchors*\n\na\n"),
            ("subfolder/other2.md", "# Title *anchors*\n\na\n"),
        ],
        &["file_link.txt", "subfolder/file_link2.txt"],
        &[
            ("#title", "Title with nested"),
            ("#title", "plain text"),
            ("#title", "nested syntax"),
            ("index.html", "Title with nested"),
            ("index.html", "nested syntax"),
            ("_downloads/file_link.txt", "download link"),
            (
                "_downloads/subfolder/file_link2.txt",
                "subfolder/file_link2.txt",
            ),
            ("#insidecodeblock", "fence"),
            ("#title-anchors", "Title anchors"),
            ("#title-anchors", "Title anchors"),
            ("other.html#title-anchors", "Title anchors"),
            ("other.html#title-anchors", "Title anchors"),
            ("subfolder/other2.html#title-anchors", "Title anchors"),
            ("#unknown", "#unknown"),
            ("#unknown", "hallo"),
            ("#image-in-title", "link up"),
        ],
        &["#unknown", "#unknown"],
    );
}

#[test]
fn test_links_in_the_content_and_text_of_directives_resolve_alike() {
    // Given — in an admonition and its title, a caption and a table
    let source = "(here)=\n# Here\n\n```{admonition} See [](#here)\n[a][b]\n```\n\n\
        ```{figure} a.png\n[](b.md)\n```\n\n```{list-table}\n* - [](#here)\n```\n\n[b]: b.md\n";

    // When / Then
    assert_links(
        source,
        0,
        &[("b.md", "# B\n")],
        &[],
        &[
            ("#here", "Here"),
            ("b.html", "a"),
            ("b.html", "B"),
            ("#here", "Here"),
        ],
        &[],
    );
}

#[test]
fn test_an_ambiguous_role_proposes_the_spelling_of_its_page() {
    // Given — as the site rule renders it, by the name without the suffix
    let page = "```{py:module} a\n```\n```{py:function} f()\n```\n\
                ```{py:module} b\n```\n```{py:function} f()\n```\n\
                ```{py:module} c\n```\n\n{any}`f`\n";
    let site = Site {
        documents: &[("index.md", page)],
        files: &[],
        anchors: 0,
    };

    // When
    let (_, broken) = site.first_page();

    // Then
    let messages: Vec<String> = broken.iter().map(BrokenLink::message).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("{py:func}`a.f`"), "{messages:?}");
}

#[test]
fn test_a_heading_with_a_link_has_its_text_in_the_title_and_the_index() {
    // Given
    let config = load_parser_config("[myst]\nheading_anchors = 1\n").expect("valid");
    let ctx = ParseCtx::default().with_parser_config(&config);

    // When
    let document = rinx_parser::parse("a.md", "# A [b *c*](d.md)\n", &ctx).document;

    // Then
    let Some(rinx_ast::Node::Heading { text, slug, .. }) = document.nodes.first() else {
        panic!("a heading");
    };
    assert_eq!(inline_plain_text(text), "A b c");
    assert_eq!(
        slug.as_ref().map(rinx_ast::HeadingSlug::as_str),
        Some("a-b-c")
    );
}
