//! Anonymous hyperlink references (`` `text`__ ``) resolved end to end:
//! parsed, analysed and rendered the way docutils' `AnonymousHyperlinks`
//! pairs them — the n-th reference of a document with its n-th anonymous
//! target, in the order both are *written*, whatever holds them and however
//! the page shows it.

use rinx_analyzer as analyzer;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser as parser;
use rinx_renderer as renderer;
use rinx_renderer::EntityTemplates;
use rinx_renderer::config::SiteConfig;

/// A `req` declaring two sections in the order `rationale`, `verification`,
/// drawn by the template `req.html` when `templated`.
fn schema(templated: bool) -> EntitySchema {
    let template = if templated {
        "template = \"req.html\""
    } else {
        ""
    };
    load_schema(
        &format!(
            r#"
            [[entity_type]]
            name = "req"
            {template}

              [[entity_type.attribute]]
              name = "status"
              type = "string"

              [[entity_type.section]]
              name = "rationale"

              [[entity_type.section]]
              name = "verification"
            "#
        ),
        &NoReservedNames,
    )
    .expect("the test schema should load")
}

/// The rendered HTML of `input` as a document of its own, and the texts of
/// its broken links.
fn render_with(
    input: &str,
    schema: &EntitySchema,
    config: &SiteConfig,
    templates: &EntityTemplates,
) -> (String, Vec<String>) {
    let ctx = parser::ParseCtx::default().with_schema(schema);
    let ast = parser::parse("page.rst", input, &ctx).document;
    let index = analyzer::build_project_index(std::slice::from_ref(&ast), "page.rst", schema);
    let output = renderer::render_with_assets(
        &ast,
        &index,
        &ast.path,
        config,
        &renderer::EmbeddedAssets::new(),
        schema,
        templates,
    );
    let broken = output
        .broken_links
        .into_iter()
        .map(|link| link.target)
        .collect();
    (output.html, broken)
}

/// [`render_with`] a site's defaults.
fn render(input: &str) -> (String, Vec<String>) {
    render_with(
        input,
        &schema(false),
        &SiteConfig::default(),
        &EntityTemplates::new(),
    )
}

/// Asserts that `html` links each of `texts` to `https://<text>.example`.
fn assert_links_each_to_its_own(html: &str, texts: &[&str]) {
    for text in texts {
        let link = format!("<a href=\"https://{text}.example\">{text}</a>");
        assert!(html.contains(&link), "expected {link} in:\n{html}");
    }
}

#[test]
fn test_e2e_anonymous_targets_pair_with_their_references_in_every_container() {
    // Given — a reference and its target inside each construct holding body
    // content, between a pair before it and one after it
    let body = "See `inner`__.\n\n__ https://inner.example\n";
    let indented = |width: usize| {
        let pad = " ".repeat(width);
        body.lines()
            .map(|line| match line {
                "" => "\n".to_string(),
                _ => format!("{pad}{line}\n"),
            })
            .collect::<String>()
    };
    let directive = |marker: &str| format!("{marker}\n\n{}", indented(3));
    let containers = [
        ("bullet list", format!("- {}", indented(2).trim_start())),
        (
            "enumerated list",
            format!("1. {}", indented(3).trim_start()),
        ),
        ("definition list", format!("term\n{}", indented(3))),
        ("option list", format!("-a  {}", indented(4).trim_start())),
        ("block quote", indented(3)),
        (
            "grid table",
            "\
+--------------------------+
| See `inner`__.           |
|                          |
| __ https://inner.example |
+--------------------------+
"
            .to_string(),
        ),
        (
            "list table",
            format!(".. list-table::\n\n   * - {}", indented(7).trim_start()),
        ),
        ("admonition", directive(".. note::")),
        ("version change", directive(".. versionadded:: 1.0")),
        ("seealso", directive(".. seealso::")),
        ("domain object", directive(".. py:function:: f()")),
        (
            "glossary",
            format!(".. glossary::\n\n   term\n{}", indented(6)),
        ),
        (
            "figure legend",
            format!(".. figure:: a.png\n\n   Caption.\n\n{}", indented(3)),
        ),
        ("dropdown", directive(".. dropdown:: Title")),
        ("rst-example", directive(".. rst-example:: Title")),
        (
            "markup example",
            format!(
                ".. markup-example::\n\n   .. rst-example::\n\n{}\n   .. myst-example::\n\n      Text.\n",
                indented(6)
            ),
        ),
        (
            "grid item",
            format!(".. grid:: 1\n\n   .. grid-item::\n\n{}", indented(6)),
        ),
        ("entity", directive(".. req::\n   :id: REQ_001")),
        (
            "entity section",
            format!(
                ".. req::\n   :id: REQ_001\n\n   .. rationale::\n\n{}",
                indented(6)
            ),
        ),
        ("stray entity section", directive(".. rationale::")),
        (
            "entity update",
            format!(
                ".. req::\n   :id: REQ_001\n\n{}",
                directive(".. entity-update:: REQ_001\n   :status: closed")
            ),
        ),
    ];

    for (container, written) in containers {
        let input = format!(
            "First `before`__.\n\n__ https://before.example\n\n{written}\nThen `after`__.\n\n__ https://after.example\n"
        );

        // When
        let (html, broken) = render(&input);

        // Then
        assert!(broken.is_empty(), "{container}: {broken:?} in\n{input}");
        assert_links_each_to_its_own(&html, &["before", "inner", "after"]);
    }
}

#[test]
fn test_e2e_anonymous_references_in_captions_and_titles_take_their_turn() {
    // Given — references in the inline content a construct holds beside its
    // body
    let input = "\
.. figure:: a.png

   See `caption`__.

   And `legend`__.

term `term`__
   Definition `definition`__.

.. dropdown:: Title `title`__

   Body `body`__.

Words:

   Quoted `quoted`__.

   -- An `author`__

| Line `line`__
|   nested `nested`__

__ https://caption.example
__ https://legend.example
__ https://term.example
__ https://definition.example
__ https://title.example
__ https://body.example
__ https://quoted.example
__ https://author.example
__ https://line.example
__ https://nested.example
";

    // When
    let (html, broken) = render(input);

    // Then
    assert!(broken.is_empty(), "{broken:?}");
    assert_links_each_to_its_own(
        &html,
        &[
            "caption",
            "legend",
            "term",
            "definition",
            "title",
            "body",
            "quoted",
            "author",
            "line",
            "nested",
        ],
    );
}

#[test]
fn test_e2e_a_reference_in_a_button_label_keeps_its_target() {
    // Given — a label's reference is shown as text, the button being a link
    // already
    let input = "\
.. button-link:: https://example.com

   Go `there`__

See `after`__.

__ https://there.example
__ https://after.example
";

    // When
    let (html, broken) = render(input);

    // Then — it still is the document's first reference
    assert!(broken.is_empty(), "{broken:?}");
    assert_links_each_to_its_own(&html, &["after"]);
}

#[test]
fn test_e2e_a_reference_in_a_hidden_entity_update_keeps_its_target() {
    // Given
    let input = "\
.. req::
   :id: REQ_001

.. entity-update:: REQ_001
   :status: closed

   As `hidden`__ says.

See `after`__.

__ https://hidden.example
__ https://after.example
";
    let config = SiteConfig {
        show_entity_updates: false,
        ..SiteConfig::default()
    };

    // When
    let (html, broken) = render_with(input, &schema(false), &config, &EntityTemplates::new());

    // Then
    assert!(broken.is_empty(), "{broken:?}");
    assert!(!html.contains("hidden"), "{html}");
    assert_links_each_to_its_own(&html, &["after"]);
}

#[test]
fn test_e2e_references_in_entity_sections_pair_as_written_not_as_shown() {
    // Given — sections written in the opposite of the schema's order, which
    // is the one the page shows them in
    let input = "\
.. req::
   :id: REQ_001

   .. verification::

      See `verification`__.

   .. rationale::

      See `rationale`__.

__ https://verification.example
__ https://rationale.example
";

    // When
    let (html, broken) = render(input);

    // Then
    assert!(broken.is_empty(), "{broken:?}");
    assert!(
        html.find("https://rationale.example") < html.find("https://verification.example"),
        "the page shows the declared order:\n{html}"
    );
    assert_links_each_to_its_own(&html, &["verification", "rationale"]);
}

#[test]
fn test_e2e_a_justification_in_an_entity_template_consumes_no_target() {
    // Given — a template showing the update's justification above the
    // entity, which the page shows again where it is written
    let input = "\
.. req::
   :id: REQ_001

   See `content`__.

.. entity-update:: REQ_001
   :status: closed

   As `reason`__ says.

   __ https://content.example
   __ https://reason.example

See `after`__.

__ https://after.example
";
    let templates =
        EntityTemplates::from([("req.html".to_string(), "<i>{{ content }}</i>".to_string())]);

    // When
    let (html, _) = render_with(input, &schema(true), &SiteConfig::default(), &templates);

    // Then
    assert_links_each_to_its_own(&html, &["content", "reason", "after"]);
}

#[test]
fn test_e2e_a_justification_in_an_entity_template_links_its_own_targets() {
    // Given — a justification carrying its target, shown by a template
    let input = "\
See `before`__.

__ https://before.example

.. entity-update:: REQ_001
   :status: closed

   As `reason`__ says.

   __ https://reason.example

.. req::
   :id: REQ_001
";
    let templates = EntityTemplates::from([(
        "req.html".to_string(),
        "{% for change in history.attributes.status.applied %}<i>{{ change.justification }}</i>{% endfor %}"
            .to_string(),
    )]);

    // When
    let (html, broken) = render_with(input, &schema(true), &SiteConfig::default(), &templates);

    // Then — in the update's own box and in the template alike
    assert!(broken.is_empty(), "{broken:?}");
    assert_links_each_to_its_own(&html, &["before"]);
    assert_eq!(
        html.matches("<a href=\"https://reason.example\">reason</a>")
            .count(),
        2,
        "{html}"
    );
}
