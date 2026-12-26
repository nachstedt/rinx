//! The `id`s of a page, end to end: no two alike, and every link — a `:ref:`,
//! a `name_`, a toctree entry, a table of contents, the index's outline —
//! landing on the element it names. Which of two claimants keeps an id is
//! what `sphinx-build` 9.1 does with the same source, though it spells the
//! other's `id1` where rinx writes docutils' own `<id>-1`.

use rinx_analyzer as analyzer;
use rinx_ast as ast;
use rinx_parser as parser;
use rinx_renderer as renderer;

/// The page `source` builds, as `page.rst` of a project whose `index.rst`
/// lists it, with that index page.
fn build(source: &str) -> (String, String) {
    let documents: Vec<ast::Document> = [
        ("page.rst", source),
        ("index.rst", "Index\n=====\n\n.. toctree::\n\n   page\n"),
    ]
    .iter()
    .map(|(path, text)| parser::parse(path, text, &parser::ParseCtx::default()).document)
    .collect();
    let index = analyzer::build_project_index(
        &documents,
        "index.rst",
        &rinx_entity::EntitySchema::default(),
    );
    let html = |document: &ast::Document| {
        let output = renderer::render(document, &index, &document.path);
        assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
        output.html
    };
    (html(&documents[0]), html(&documents[1]))
}

/// What follows each `marker` in `html`, up to the closing quote.
fn attributes<'h>(html: &'h str, marker: &str) -> Vec<&'h str> {
    html.split(marker)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// Asserts that no `id` of `page` repeats, and that every link to an element
/// of it — from itself or from `index_page` — names one it has.
fn assert_ids_are_unique_and_linked(page: &str, index_page: &str) {
    let mut ids = attributes(page, " id=\"");
    ids.sort_unstable();
    for pair in ids.windows(2) {
        assert_ne!(pair[0], pair[1], "{page}");
    }
    let linked = attributes(page, "href=\"#")
        .into_iter()
        .chain(attributes(index_page, "href=\"page.html#"));
    for fragment in linked {
        assert!(ids.binary_search(&fragment).is_ok(), "#{fragment}: {page}");
    }
}

#[test]
fn test_e2e_a_section_below_a_label_of_its_title_gets_an_id_of_its_own() {
    // Given — the label stands above a paragraph, not above the section.
    let source = "\
Title
=====

.. _setup:

Some paragraph, see :ref:`it <setup>` and `Setup`_.

Setup
-----

Text.
";

    // When
    let (page, index_page) = build(source);

    // Then
    assert_ids_are_unique_and_linked(&page, &index_page);
    assert!(page.contains("<a id=\"setup\"></a>\n<p>Some"), "{page}");
    assert!(page.contains("<h2 id=\"setup-1\">Setup</h2>"), "{page}");
    assert_eq!(attributes(&page, "href=\""), ["page.html#setup", "#setup"]);
    assert!(
        index_page.contains("href=\"page.html#setup-1\""),
        "{index_page}"
    );
}

#[test]
fn test_e2e_a_label_below_a_section_of_its_name_gets_an_id_of_its_own() {
    // Given
    let source = "\
Title
=====

Setup
-----

See :ref:`it <setup>` and `Setup`_.

.. _setup:

Some paragraph.
";

    // When
    let (page, index_page) = build(source);

    // Then — the section keeps its URL, and the references follow the label.
    assert_ids_are_unique_and_linked(&page, &index_page);
    assert!(page.contains("<h2 id=\"setup\">Setup</h2>"), "{page}");
    assert!(page.contains("<a id=\"setup-1\"></a>\n<p>Some"), "{page}");
    assert_eq!(
        attributes(&page, "href=\""),
        ["page.html#setup-1", "#setup-1"]
    );
    assert!(
        index_page.contains("href=\"page.html#setup\""),
        "{index_page}"
    );
}

#[test]
fn test_e2e_every_construct_with_a_name_keeps_clear_of_the_sections() {
    // Given — each directive taking a `:name:`, below a section of that
    // name and above another.
    let directives = [
        ".. figure:: x.png\n   :name: setup\n\n   Caption\n",
        ".. image:: x.png\n   :name: setup\n",
        ".. code-block:: python\n   :name: setup\n\n   x\n",
        ".. table::\n   :name: setup\n\n   = =\n   a b\n   = =\n",
        ".. list-table::\n   :name: setup\n\n   * - a\n",
        ".. dropdown:: More\n   :name: setup\n\n   Text.\n",
        ".. rst-example::\n   :name: setup\n\n   Text.\n",
        ".. markup-example::\n   :name: setup\n\n   .. rst-example::\n\n      Text.\n\n   .. myst-example::\n\n      Text.\n",
        ".. rubric:: More\n   :name: setup\n",
        ".. uml::\n   :name: setup\n\n   a -> b\n",
        ".. contents::\n   :name: setup\n",
        ".. toctree::\n   :name: setup\n   :hidden:\n",
    ];
    for directive in directives {
        let source = format!(
            "Title\n=====\n\nSetup\n-----\n\n:ref:`x <setup>`\n\n{directive}\nSetup\n-----\n\nText.\n"
        );

        // When
        let (page, index_page) = build(&source);

        // Then
        assert_ids_are_unique_and_linked(&page, &index_page);
        assert!(page.contains("<h2 id=\"setup\">"), "{page}");
        assert_eq!(attributes(&page, "href=\"page.html#"), ["setup-1"]);
        assert_eq!(page.matches(" id=\"setup-1\"").count(), 1, "{page}");
        assert!(page.contains("id=\"setup-2\""), "{page}");
    }
}

#[test]
fn test_e2e_every_name_is_spelled_as_docutils_spells_an_id() {
    // Given — each construct with a name, called `My na_me`
    let constructs = [
        ".. _My na_me:\n\nText.\n",
        "_`My na_me`\n",
        ".. figure:: x.png\n   :name: My na_me\n\n   Caption\n",
        ".. image:: x.png\n   :name: My na_me\n",
        ".. code-block:: python\n   :name: My na_me\n\n   x\n",
        ".. table::\n   :name: My na_me\n\n   = =\n   a b\n   = =\n",
        ".. list-table::\n   :name: My na_me\n\n   * - a\n",
        ".. csv-table::\n   :name: My na_me\n\n   a\n",
        ".. dropdown:: More\n   :name: My na_me\n\n   Text.\n",
        ".. rst-example::\n   :name: My na_me\n\n   Text.\n",
        ".. markup-example::\n   :name: My na_me\n\n   .. rst-example::\n\n      Text.\n\n   .. myst-example::\n\n      Text.\n",
        ".. rubric:: More\n   :name: My na_me\n",
        ".. uml::\n   :name: My na_me\n\n   a -> b\n",
        ".. contents::\n   :name: My na_me\n",
        ".. toctree::\n   :name: My na_me\n   :hidden:\n",
    ];
    for construct in constructs {
        let source = format!(
            "Title\n=====\n\n:ref:`x <My na_me>` `my na_me`_ alias_\n\n\
             .. _alias: `my na_me`_\n\n{construct}\nEnd\n---\n"
        );

        // When
        let (page, index_page) = build(&source);

        // Then — where every kind of reference leads
        assert_ids_are_unique_and_linked(&page, &index_page);
        assert_eq!(page.matches(" id=\"my-na-me\"").count(), 1, "{page}");
        assert_eq!(page.matches("#my-na-me\"").count(), 3, "{page}");
    }
}

#[test]
fn test_e2e_names_spelled_as_one_id_are_told_apart() {
    // Given — two labels and a section whose ids docutils spells alike
    let source = "\
Title
=====

:ref:`x <foo_bar>` :ref:`y <foo.bar>` `Foo bar`_

.. _foo_bar:

One.

.. _foo.bar:

Two.

Foo bar
-------
";

    // When
    let (page, index_page) = build(source);

    // Then
    assert_ids_are_unique_and_linked(&page, &index_page);
    assert_eq!(
        attributes(&page, "href=\"page.html#"),
        ["foo-bar", "foo-bar-1"]
    );
    assert_eq!(attributes(&page, "href=\"#"), ["foo-bar-2"]);
    assert!(
        index_page.contains("href=\"page.html#foo-bar-2\""),
        "{index_page}"
    );
}

#[test]
fn test_e2e_an_equation_is_linked_by_the_id_it_carries() {
    // Given — a label no id can be spelled like
    let source = "\
Title
=====

.. math::
   :label: eq:my_sum 1

   a

See :eq:`eq:my_sum 1`.
";

    // When
    let (page, index_page) = build(source);

    // Then
    assert_ids_are_unique_and_linked(&page, &index_page);
    assert_eq!(
        attributes(&page, "href=\"page.html#"),
        ["equation-eq-my-sum-1"]
    );
    assert_eq!(page.matches(" id=\"equation-eq-my-sum-1\"").count(), 1);
}

#[test]
fn test_e2e_sections_keep_clear_of_definitions_with_ids_of_their_own() {
    // Given
    let source = "\
Title
=====

Term widget
-----------

.. glossary::

   widget
      A thing, see :term:`widget`.

Equation euler
--------------

.. math::
   :label: euler

   a

See :eq:`euler`.

Index 0
-------

.. index:: loop

Text.
";

    // When
    let (page, index_page) = build(source);

    // Then
    assert_ids_are_unique_and_linked(&page, &index_page);
    for id in [
        "term-widget-1",
        "term-widget",
        "equation-euler-1",
        "equation-euler",
        "index-0-1",
        "index-0",
    ] {
        assert_eq!(
            page.matches(&format!(" id=\"{id}\"")).count(),
            1,
            "{id}: {page}"
        );
    }
}

#[test]
fn test_e2e_tables_of_contents_keep_clear_of_labels_and_each_other() {
    // Given — a label named like the block's default title, and two blocks
    // whose entries the headings link back to.
    let source = "\
Title
=====

.. contents::

.. contents:: Again

.. _contents:

Text, see :ref:`x <contents>`.

Toc entry 1
-----------

Again
-----
";

    // When
    let (page, index_page) = build(source);

    // Then
    assert_ids_are_unique_and_linked(&page, &index_page);
    assert!(page.contains("<a id=\"contents\"></a>"), "{page}");
    assert!(page.contains("<h2 id=\"toc-entry-1\">"), "{page}");
}
