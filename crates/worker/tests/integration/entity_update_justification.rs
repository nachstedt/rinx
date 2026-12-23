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
    let ctx = parser::ParseCtx::default().with_schema(&schema);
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

#[test]
fn test_e2e_a_justification_shown_only_in_the_copy_is_reported_without_a_wrong_position() {
    // Given — a site that hides the update's own box
    let updates = updates_with(":ref:`nope`");
    let hidden = SiteConfig {
        show_entity_updates: false,
        ..SiteConfig::default()
    };

    // When
    let pages = render_site(
        &[("reqs.rst", REQS), ("specs/updates.rst", &updates)],
        &hidden,
        true,
    );

    // Then
    assert!(pages[1].broken_links.is_empty());
    let [broken] = &pages[0].broken_links[..] else {
        panic!("{:?}", pages[0].broken_links);
    };
    assert_eq!(broken.target, "nope");
    assert_eq!(broken.span, None);
}

#[test]
fn test_e2e_a_justification_shown_only_in_the_copy_on_its_page_carries_its_ids() {
    // Given
    let updates = format!(
        ".. req::\n   :id: REQ_001\n\n{}",
        updates_with(".. py:function:: bar()\n\n:py:func:`bar`")
    );
    let hidden = SiteConfig {
        show_entity_updates: false,
        ..SiteConfig::default()
    };

    // When
    let pages = render_site(&[("specs/updates.rst", &updates)], &hidden, true);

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
