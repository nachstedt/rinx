//! An entity update's justification shown by an entity's template, which is a
//! copy: written in one document, shown on the page of another. Rendered end
//! to end, it must say what the original does — each reference leading where
//! it leads there — and leave to the original what a page or a site has once:
//! its ids, its index entries and its diagnostics.

use rinx_analyzer as analyzer;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser as parser;
use rinx_renderer as renderer;
use rinx_renderer::config::SiteConfig;
use rinx_renderer::{EntityTemplates, RenderOutput};

const COPY_START: &str = "<section class=\"copy\">";
const COPY_END: &str = "</section>";

/// A `req` drawn by the template `req.html`.
fn schema() -> EntitySchema {
    load_schema(
        r#"
        [[entity_type]]
        name = "req"
        template = "req.html"

          [[entity_type.attribute]]
          name = "status"
          type = "string"
        "#,
        &NoReservedNames,
    )
    .expect("the test schema should load")
}

/// The pages of `documents`, given as path and source, with every `req` drawn
/// as the justifications of what was done to its `status` — or, unless
/// `shows_history`, as nothing.
fn render_site(
    documents: &[(&str, &str)],
    config: &SiteConfig,
    shows_history: bool,
) -> Vec<RenderOutput> {
    let schema = schema();
    let math = "[myst]\nenable_extensions = [\"amsmath\"]\n";
    let parser_config = parser::load_parser_config(math).expect("a valid one");
    let ctx = parser::ParseCtx::default()
        .with_schema(&schema)
        .with_parser_config(&parser_config);
    let documents: Vec<_> = documents
        .iter()
        .map(|(path, source)| parser::parse(path, source, &ctx).document)
        .collect();
    let index = analyzer::build_project_index(&documents, &documents[0].path, &schema);
    // As the render action reads it.
    let index = serde_json::from_str(&serde_json::to_string(&index).unwrap()).unwrap();
    let template = if shows_history {
        format!(
            "{{% for change in history.attributes.status.applied %}}\
             {COPY_START}{{{{ change.justification }}}}{COPY_END}{{% endfor %}}"
        )
    } else {
        "<hr>".to_string()
    };
    let templates = EntityTemplates::from([("req.html".to_string(), template)]);
    documents
        .iter()
        .map(|document| {
            renderer::render_with_assets(
                document,
                &index,
                &document.path,
                config,
                &renderer::EmbeddedAssets::new(),
                &schema,
                &templates,
            )
        })
        .collect()
}

/// The text of `html` between `start` and the next `end`.
fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let from = html.find(start).expect(start) + start.len();
    let length = html[from..].find(end).expect(end);
    &html[from..from + length]
}

/// The justification a page shows in the update's own box.
fn original(html: &str) -> &str {
    between(
        html,
        "<div class=\"entity-update-justification\">",
        "</div>",
    )
}

/// The justification a page shows through the entity's template.
fn copy(html: &str) -> &str {
    between(html, COPY_START, COPY_END)
}

/// The number of times each `id` stands in `html`, for those standing there
/// more than once.
fn repeated_ids(html: &str) -> Vec<(&str, usize)> {
    let mut counts = std::collections::BTreeMap::new();
    for rest in html.split(" id=\"").skip(1) {
        let id = rest.split('"').next().unwrap_or_default();
        *counts.entry(id).or_insert(0) += 1;
    }
    counts.into_iter().filter(|(_, count)| *count > 1).collect()
}

/// A document at `specs/updates.rst` defining one target of every kind, and
/// justifying an update with `body`.
fn updates_with(body: &str) -> String {
    let body = body.replace('\n', "\n   ");
    format!(
        "\
Updates
=======

.. _ext: https://ext.example
.. _near: near.html

.. py:module:: pkg

.. py:function:: foo()

.. c:namespace:: geometry

.. c:function:: int area(void)

.. program:: tool

.. option:: -v

.. glossary::

   word
      Meaning.

.. math:: x
   :label: sum

.. figure:: a.png
   :name: fig

   Caption

.. _label:

Section
-------

See `before`__.

__ https://before.example

.. entity-update:: REQ_001
   :status: closed

   {body}

See `after`__.

.. __: https://anon.example
.. __: https://after.example
"
    )
}

const REQS: &str = "\
Requirements
============

An :index:`own` entry.

.. toctree::
   :numbered:

   specs/updates

.. req::
   :id: REQ_001
";

#[test]
fn test_e2e_every_reference_in_a_copied_justification_leads_where_the_original_does() {
    let numbered = SiteConfig {
        numfig: true,
        ..SiteConfig::default()
    };
    for (written, in_its_document, in_the_copy) in [
        (
            ":py:func:`foo`",
            "#py:function:pkg.foo",
            "specs/updates.html#py:function:pkg.foo",
        ),
        (
            ":any:`foo`",
            "#py:function:pkg.foo",
            "specs/updates.html#py:function:pkg.foo",
        ),
        (
            ":c:func:`area`",
            "#c:function:geometry.area",
            "specs/updates.html#c:function:geometry.area",
        ),
        (
            ":option:`-v`",
            "#std:cmdoption:tool.-v",
            "specs/updates.html#std:cmdoption:tool.-v",
        ),
        (":term:`word`", "#term-word", "specs/updates.html#term-word"),
        (":numref:`fig`", "#fig", "specs/updates.html#fig"),
        (
            ":eq:`sum`",
            "#equation-sum",
            "specs/updates.html#equation-sum",
        ),
        (":ref:`label`", "#label", "specs/updates.html#label"),
        (":doc:`updates`", "updates.html", "specs/updates.html"),
        (":any:`updates`", "updates.html", "specs/updates.html"),
        (
            ":download:`f.txt`",
            "../_downloads/specs/f.txt",
            "_downloads/specs/f.txt",
        ),
        ("ext_", "https://ext.example", "https://ext.example"),
        ("near_", "near.html", "specs/near.html"),
        ("label_", "#label", "specs/updates.html#label"),
        ("Section_", "#section", "specs/updates.html#section"),
        ("`x <label_>`__", "#label", "specs/updates.html#label"),
        ("`x`__", "https://anon.example", "https://anon.example"),
        (
            ".. button-link:: #label",
            "#label",
            "specs/updates.html#label",
        ),
        (
            ".. image:: a.png\n   :target: label_",
            "#label",
            "specs/updates.html#label",
        ),
    ] {
        // Given
        let updates = updates_with(written);

        // When
        let pages = render_site(
            &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
            &numbered,
            true,
        );

        // Then — `original` may name the page itself, as `updates.html#…`
        let (reqs, updates) = (copy(&pages[0].html), original(&pages[1].html));
        let links_original = [
            in_its_document.to_string(),
            format!("updates.html{in_its_document}"),
        ]
        .iter()
        .any(|href| updates.contains(&format!("href=\"{href}\"")));
        assert!(links_original, "{written}: {updates}");
        assert!(
            reqs.contains(&format!("href=\"{in_the_copy}\"")),
            "{written}: {reqs}"
        );
        assert!(pages[0].broken_links.is_empty(), "{written}");
        assert!(pages[1].broken_links.is_empty(), "{written}");
    }
}

#[test]
fn test_e2e_a_copied_image_is_found_where_it_is_written() {
    // Given
    let updates = updates_with(".. image:: b.png");

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then
    assert!(copy(&pages[0].html).contains("src=\"_images/specs/b.png\""));
}

#[test]
fn test_e2e_a_copied_figure_shows_the_number_it_has_where_it_is_written() {
    // Given — the document has a figure before the update
    let updates = updates_with(".. figure:: b.png\n\n   Copied");
    let numbered = SiteConfig {
        numfig: true,
        ..SiteConfig::default()
    };

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &numbered,
        true,
    );

    // Then
    let caption = "<span class=\"caption-number\">Fig. 1.2 </span>Copied";
    assert!(pages[1].html.contains(caption), "{}", pages[1].html);
    assert!(copy(&pages[0].html).contains(caption), "{}", pages[0].html);
}

#[test]
fn test_e2e_a_justification_copied_within_its_document_keeps_the_scope_it_is_written_in() {
    // Given — the entity stands where neither the module nor the program is
    // set
    let updates = format!(
        ".. req::\n   :id: REQ_001\n\n{}",
        updates_with(":py:func:`foo` :option:`-v` `x`__ label_")
    );

    // When
    let pages = render_site(
        &[("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then
    let html = &pages[0].html;
    assert_eq!(copy(html), original(html));
    assert!(!html.contains("broken-link"), "{html}");
}

/// A justification holding everything that carries an `id`.
const DEFINING: &str = "\
:index:`entry` and :pep:`8`.

.. _inner:

.. index:: single: thing

.. py:function:: bar()

.. option:: -q

.. glossary::

   inner word
      Meaning.

.. math:: y
   :label: inner-sum

.. figure:: c.png
   :name: inner-fig

   Caption

.. req::
   :id: REQ_002
";

#[test]
fn test_e2e_a_copied_justification_leaves_its_ids_to_the_original() {
    for shows_history in [true, false] {
        // Given
        let updates = format!(".. req::\n   :id: REQ_001\n\n{}", updates_with(DEFINING));

        // When
        let pages = render_site(
            &[("specs/updates.rst", &updates), ("reqs.rst", "Other\n")],
            &SiteConfig::default(),
            shows_history,
        );

        // Then
        let html = &pages[0].html;
        assert_eq!(repeated_ids(html), []);
        let written = &html[html.find("entity-update-justification").unwrap()..];
        for id in [
            "index-0",
            "index-1",
            "index-2",
            "inner",
            "py:function:pkg.bar",
            "std:cmdoption:tool.-q",
            "term-inner-word",
            "equation-inner-sum",
            "inner-fig",
        ] {
            assert!(written.contains(&format!("id=\"{id}\"")), "{id}: {html}");
        }
    }
}

#[test]
fn test_e2e_a_justification_copied_from_another_document_adds_no_id_to_the_page() {
    // Given
    let updates = updates_with(DEFINING);

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then
    assert_eq!(repeated_ids(&pages[0].html), []);
    assert!(!copy(&pages[0].html).contains(" id="), "{}", pages[0].html);
}

#[test]
fn test_e2e_a_copied_justification_is_reported_once_where_it_is_written() {
    // Given
    let updates = updates_with(":ref:`nope`, :math:`\\bogus` and nowhere_");

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then
    assert!(pages[0].broken_links.is_empty());
    assert!(pages[0].math_errors.is_empty());
    assert_eq!(pages[1].broken_links.len(), 2);
    assert_eq!(pages[1].math_errors.len(), 1);
}

/// A site that hides the updates' own boxes.
fn hiding_updates() -> SiteConfig {
    SiteConfig {
        show_entity_updates: false,
        ..SiteConfig::default()
    }
}

/// One mistake of every kind a justification can hold.
const MISTAKEN: &str = "\
:ref:`nope`, :math:`\\bogus`, nowhere_, `none`__ and :py:exc:`foo`.

.. code-block:: nolanguage

   x

.. image:: missing.png
   :loading: embed

.. entity-table::
   :types: req
   :filter: status == \"never\"

.. uml::
   :config: nopreamble

   a -> b
";

/// What `page` reports, as code and line.
fn findings(page: &RenderOutput) -> Vec<(&'static str, Option<usize>)> {
    page.diagnostics()
        .iter()
        .map(|diagnostic| {
            let line = diagnostic.span.map(|span| span.start.line as usize);
            (diagnostic.code.as_str(), line)
        })
        .collect()
}

#[test]
fn test_e2e_a_hidden_justification_is_reported_where_it_is_written_like_a_shown_one() {
    // Given
    let updates = updates_with(MISTAKEN);
    let documents = [("reqs.rst", REQS), ("specs/updates.rst", &*updates)];
    let shown = findings(&render_site(&documents, &SiteConfig::default(), true)[1]);
    assert!(shown.len() >= 8, "{shown:?}");
    assert!(shown.iter().all(|(_, line)| line.is_some()), "{shown:?}");

    // Whether a template shows a copy or nothing shows the justification
    for shows_history in [true, false] {
        // When
        let pages = render_site(&documents, &hiding_updates(), shows_history);

        // Then
        assert_eq!(findings(&pages[0]), [], "{shows_history}");
        assert_eq!(findings(&pages[1]), shown, "{shows_history}");
    }
}

#[test]
fn test_e2e_a_hidden_justification_is_reported_once_on_the_page_of_its_entity() {
    // Given — one update nested in another, both hidden
    let updates = format!(
        ".. req::\n   :id: REQ_001\n\n{}",
        updates_with(
            ":ref:`nope`\n\n.. entity-update:: REQ_001\n   :status: draft\n\n   :ref:`inner`"
        )
    );

    // When
    let pages = render_site(&[("specs/updates.rst", &updates)], &hiding_updates(), true);

    // Then
    let targets: Vec<&str> = pages[0]
        .broken_links
        .iter()
        .map(|link| link.target.as_str())
        .collect();
    assert_eq!(targets, ["nope", "inner"]);
}

#[test]
fn test_e2e_a_noqa_in_a_hidden_justification_covers_it() {
    // Given
    let updates = updates_with(".. noqa: link.broken-ref\n\nSee :ref:`nope`.");
    let document = parser::parse("specs/updates.rst", &updates, &parser::ParseCtx::default());

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &hiding_updates(),
        true,
    );

    // Then
    assert!(pages[0].broken_links.is_empty());
    assert_eq!(pages[1].broken_links.len(), 1);
    let reported =
        rinx_ast::retain_reportable(&pages[1].broken_links, &document.document.suppressions);
    assert_eq!(reported.count(), 0);
}

#[test]
fn test_e2e_a_hidden_justification_leaves_nothing_on_its_page() {
    // Given — a page whose later content depends on what came before, with
    // and without a justification changing all of that
    let page = |justification: &str| {
        format!(
            "\
Page
====

.. entity-update:: REQ_001
   :status: closed

   {}

.. contents::

Section
-------

.. code-block::

   x = 1

.. index:: thing
",
            justification.replace('\n', "\n   ")
        )
    };
    let everything = format!(
        "{DEFINING}\n.. highlight:: c\n   :linenothreshold: 1\n\n.. contents::\n\n.. uml::\n\n   a -> b\n"
    );

    // When
    let render = |source: &str| {
        render_site(
            &[("page.rst", source), ("reqs.rst", REQS)],
            &hiding_updates(),
            true,
        )
        .swap_remove(0)
    };
    let with = render(&page(&everything));
    let without = render(&page("Plain."));

    // Then — but for the number of the index entry, counted where it is written
    let first_index_entry = "index-0";
    let later_index_entry = "index-1";
    assert!(with.html.contains(later_index_entry), "{}", with.html);
    assert_eq!(
        with.html.replace(later_index_entry, first_index_entry),
        without.html
    );
    assert_eq!(with.diagram_sources, []);
    assert_eq!(findings(&with), []);
}

#[test]
fn test_e2e_a_justification_shown_only_in_the_copy_on_its_page_carries_its_ids() {
    // Given
    let updates = format!(
        ".. req::\n   :id: REQ_001\n\n{}",
        updates_with(".. py:function:: bar()\n\n:py:func:`bar`")
    );

    // When
    let pages = render_site(&[("specs/updates.rst", &updates)], &hiding_updates(), true);

    // Then
    assert!(copy(&pages[0].html).contains("id=\"py:function:pkg.bar\""));
}

#[test]
fn test_e2e_a_highlight_language_in_a_copied_justification_ends_with_it() {
    // Given
    let updates = updates_with(".. highlight:: c");
    let reqs = format!("{REQS}\n.. code-block::\n\n   x = 1\n");

    // When
    let pages = render_site(
        &[("reqs.rst", &reqs), ("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then
    assert!(!pages[0].html.contains("highlight-c "), "{}", pages[0].html);
}

#[test]
fn test_e2e_a_hidden_justification_holding_the_updated_entity_ends() {
    // Given — the entity again in an update nested in the one made to it
    let updates = updates_with(
        "Because:\n\n.. entity-update:: REQ_001\n   :status: draft\n\n   .. req::\n      :id: REQ_001",
    );

    // When
    let pages = render_site(
        &[("reqs.rst", "Other\n"), ("specs/updates.rst", &updates)],
        &hiding_updates(),
        true,
    );

    // Then
    assert!(!pages[1].html.contains("Because:"), "{}", pages[1].html);
    assert!(pages[1].broken_links.is_empty());
}

#[test]
fn test_e2e_an_entity_in_the_justification_of_its_own_update_is_shown_once_in_the_copy() {
    // Given
    let updates = updates_with("Because:\n\n.. req::\n   :id: REQ_001");

    // When
    let pages = render_site(
        &[("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then — the entity shows the update, whose copy of the entity does not
    // show it again
    assert_eq!(pages[0].html.matches("Because:").count(), 2);
}

#[test]
fn test_e2e_the_permalink_of_a_copied_equation_leads_to_the_original() {
    // Given
    let updates = updates_with(".. math:: y\n   :label: copied");

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &SiteConfig::default(),
        true,
    );

    // Then — the copy carries no id of its own
    let permalink = |href: &str| format!("<a class=\"headerlink\" href=\"{href}\"");
    let shown = copy(&pages[0].html);
    assert!(
        shown.contains(&permalink("specs/updates.html#equation-copied")),
        "{shown}"
    );
    let written = original(&pages[1].html);
    assert!(
        written.contains(&permalink("#equation-copied")),
        "{written}"
    );
}

/// A document in Markdown with three numbered equations, the last two in the
/// justification of an update. The label takes the id that the first equation
/// without one would have.
const MARKDOWN_UPDATES: &str = "\
# Updates

```{math}
:label: 0
x
```

````{entity-update} REQ_001
:status: closed

\\begin{align}a &= b\\end{align}

> \\begin{gather}c\\end{gather}
````
";

/// The number and the link of every equation in `html` that has these.
fn equation_numbers(html: &str) -> Vec<(&str, &str)> {
    let numbers = html.split("<span class=\"eqno\">").skip(1);
    numbers
        .map(|rest| (between(rest, "(", ")"), between(rest, " href=\"", "\"")))
        .collect()
}

#[test]
fn test_e2e_a_copied_equation_without_a_label_has_the_number_of_the_original() {
    // Given
    let documents = [("reqs.rst", REQS), ("specs/updates.md", MARKDOWN_UPDATES)];

    // When
    let pages = render_site(&documents, &SiteConfig::default(), true);

    // Then — the copy carries no id of its own
    let shown = copy(&pages[0].html);
    assert_eq!(
        equation_numbers(shown),
        [
            ("2", "specs/updates.html#equation-1"),
            ("3", "specs/updates.html#equation-2")
        ],
        "{shown}"
    );
    assert!(!shown.contains(" id="), "{shown}");
    assert_eq!(
        equation_numbers(&pages[1].html),
        [
            ("1", "#equation-0"),
            ("2", "#equation-1"),
            ("3", "#equation-2")
        ]
    );
}

#[test]
fn test_e2e_a_hidden_equation_without_a_label_has_its_id_in_the_copy_on_its_page() {
    // Given
    let updates = format!("```{{req}}\n:id: REQ_001\n```\n\n{MARKDOWN_UPDATES}");

    // When
    let pages = render_site(&[("updates.md", &updates)], &hiding_updates(), true);

    // Then
    let shown = copy(&pages[0].html);
    assert_eq!(
        equation_numbers(shown),
        [("2", "#equation-1"), ("3", "#equation-2")],
        "{shown}"
    );
    assert!(shown.contains(" id=\"equation-1\""), "{shown}");
    assert!(shown.contains(" id=\"equation-2\""), "{shown}");
}
