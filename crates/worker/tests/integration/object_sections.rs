//! A heading in the content of a domain object, end to end: every way to link to
//! it, from its own page and another, leads to the id it carries.

use rinx_analyzer::build_project_index;
use rinx_ast::Document;
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, load_parser_config, parse};

const RST: &str = "\
Page
====

.. py:class:: K

   .. _lab:

   Usage
   -----

   See :ref:`lab` and `Deeper`_.

   Deeper
   ~~~~~~

   Text.

Other
-----
";

const MARKDOWN: &str = "\
# Page

```{c:function} int f(void)
(lab)=
## Usage

See {ref}`lab`, [](#lab), [](#usage) and [](#deeper).

### Deeper

Text.
```

## Other
";

/// The pages of `documents`, no link of which is broken, with slugs in Markdown.
fn pages(documents: &[(&str, &str)]) -> Vec<String> {
    let config = load_parser_config("[myst]\nheading_anchors = 3").expect("valid");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let documents: Vec<Document> = documents
        .iter()
        .map(|(path, source)| parse(path, source, &ctx).document)
        .collect();
    let index = build_project_index(&documents, "index.md", &EntitySchema::default());
    let pages = documents.iter().map(|document| {
        let output = rinx_renderer::render(document, &index, &document.path);
        assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
        output.html
    });
    pages.collect()
}

#[test]
fn test_e2e_a_heading_in_an_object_is_linked_from_its_page_and_others() {
    for (path, source) in [("page.rst", RST), ("page.md", MARKDOWN)] {
        // Given — a page that lists the other and links into it
        let index = format!(
            "# Index\n\n```{{toctree}}\npage\n```\n\n\
             {{ref}}`lab` []({path}#usage) []({path}#deeper)\n"
        );

        // When
        let pages = pages(&[(path, source), ("index.md", &index)]);

        // Then
        let [page, index] = &pages[..] else {
            panic!("two pages: {pages:?}");
        };
        for id in ["usage", "deeper"] {
            assert_eq!(page.matches(&format!(" id=\"{id}\"")).count(), 1, "{page}");
            assert!(index.contains(&format!("page.html#{id}\">")), "{index}");
        }
        assert!(page.contains("<h2 id=\"usage\">Usage</h2>"), "{page}");
        assert!(page.contains("#lab\">Usage</a>"), "{page}");
        assert!(page.contains("#deeper\">Deeper</a>"), "{page}");
        let listed = index.split("</ul>").next().expect("the toctree");
        assert!(listed.contains("#other"), "{index}");
        assert!(!listed.contains("#usage"), "as in Sphinx: {index}");
    }
}

#[test]
fn test_e2e_a_heading_in_a_module_may_be_the_title_of_the_page() {
    // Given — a page of nothing but a module, and one going on behind it
    let only = ".. py:module:: m\n\n   Mod title\n   =========\n\n   Sub\n   ---\n\n   Text.\n";
    let before = ".. py:module:: n\n\n   Msec\n   ====\n\nTitle\n=====\n\nLow\n---\n";
    let index =
        "# Index\n\n```{toctree}\n:numbered:\nonly\nbefore\n```\n\n{doc}`only` {doc}`before`\n";

    // When
    let pages = pages(&[
        ("only.rst", only),
        ("before.rst", before),
        ("index.md", index),
    ]);

    // Then — as Sphinx's titles
    let [only, _, index] = &pages[..] else {
        panic!("three pages: {pages:?}");
    };
    assert!(
        index.contains("<span class=\"doc\">Mod title</span>"),
        "{index}"
    );
    assert!(index.contains("<span class=\"doc\">Msec</span>"), "{index}");
    assert!(index.contains("1. </span>Mod title</a>"), "{index}");
    assert!(index.contains("1.1. </span>Sub</a>"), "{index}");
    assert!(only.contains("1. </span>Mod title</h1>"), "{only}");
    assert!(only.contains("1.1. </span>Sub</h2>"), "{only}");
}
