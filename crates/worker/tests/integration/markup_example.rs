//! A `.. markup-example::` through the whole pipeline: both sources are on the
//! page, but what they define is there once.

use rinx_analyzer as analyzer;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::{LoadedFile, ParseCtx, ParseFileLoader};
use rinx_renderer as renderer;
use rinx_renderer::EntityTemplates;
use rinx_renderer::config::SiteConfig;

/// A pair in reStructuredText of a label, an object, an index entry, a diagram
/// and an entity.
const PAIR: &str = "\
.. markup-example:: Everything
   :name: pair

   .. rst-example::

      .. _spot:

      See :ref:`here <spot>` and :pep:`8`.

      .. py:function:: pick(tree)

      .. index:: pear

      .. uml::

         a -> b

      .. req::
         :id: REQ_1

   .. myst-example::

      (spot)=

      See {ref}`here <spot>` and {pep}`8`.

      ```{py:function} pick(tree)
      ```

      ```{index} pear
      ```

      ```{uml}
      a -> b
      ```

      ```{req}
      :id: REQ_1
      ```
";

/// The other files of the project.
struct Files;

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        match path {
            "pair.txt" => Ok(LoadedFile {
                id: path.to_string(),
                text: PAIR.to_string(),
            }),
            _ => Err(format!("no {path}")),
        }
    }
}

fn schema() -> EntitySchema {
    let toml = "[[entity_type]]\nname = \"req\"\n";
    load_schema(toml, &NoReservedNames).expect("the test schema should load")
}

/// The page of `input`, written in the format of the suffix of `path`, with
/// `numfig` on. Nothing about it may be reported.
fn render(path: &str, input: &str) -> String {
    let schema = schema();
    let ctx = ParseCtx::new(rinx_ast::Domain::Py, &Files).with_schema(&schema);
    let document = rinx_parser::parse(path, input, &ctx).document;
    assert_eq!(document.diagnostics, [], "{input}");
    let index = analyzer::build_project_index(std::slice::from_ref(&document), path, &schema);
    assert_eq!(
        index.entities.len(),
        input.matches(".. req::").count().max(1)
    );
    let output = renderer::render_with_assets(
        &document,
        &index,
        path,
        &SiteConfig {
            numfig: true,
            ..SiteConfig::default()
        },
        &renderer::EmbeddedAssets::new(),
        &schema,
        &EntityTemplates::new(),
    );
    assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
    assert_eq!(output.diagram_sources.len(), 1);
    output.html
}

fn assert_defined_once(html: &str) {
    for once in [
        "id=\"pair\"",
        "id=\"spot\"",
        "id=\"py:function:pick\"",
        "id=\"entity-REQ_1\"",
        "id=\"index-0\"",
        "<span class=\"caption-number\">Listing 1 </span>",
        "data-sync-id=\"rst\"",
        "data-sync-id=\"myst\"",
    ] {
        assert_eq!(html.matches(once).count(), 1, "{once} in {html}");
    }
}

#[test]
fn test_e2e_what_both_sources_define_is_on_the_page_once() {
    // Given / When
    let html = render("page.rst", PAIR);

    // Then
    assert_defined_once(&html);
}

#[test]
fn test_e2e_a_pair_can_be_included_in_a_page_of_either_format() {
    for (path, input) in [
        ("page.rst", ".. include:: pair.txt\n"),
        ("page.rst", "- .. include:: pair.txt\n"),
        ("page.md", "```{include} pair.txt\n:parser: rst\n```\n"),
    ] {
        // Given / When
        let html = render(path, input);

        // Then
        assert_defined_once(&html);
    }
}
