//! What a reference to an entity shows that has no text of its own: the title of
//! the entity or, without one, its id, in whatever form it is written.

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::Document;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::{ParseCtx, load_parser_config};
use rinx_renderer::config::SiteConfig;
use rinx_renderer::{EmbeddedAssets, EntityTemplates};

/// Requirements, of which not all need a title.
const SCHEMA: &str = r#"
[[entity_type]]
name = "req"
argument = { fields = ["title"] }

  [[entity_type.attribute]]
  name = "title"
  type = "string"

[[role]]
name = "req"
types = ["req"]
"#;

/// An entity with a title and one without, declared on a page of its own.
const REQUIREMENTS: &str = "\
# Requirements

```{req} Lids & *hinges*
:id: REQ_A
```

```{req}
:id: REQ_b
```
";

/// The id of each entity on its page, and what a reference to it shows.
const TITLED: (&str, &str) = ("entity-REQ_A", "Lids &amp; *hinges*");
const UNTITLED: (&str, &str) = ("entity-REQ_b", "REQ_b");

/// The place within its page and the text of each link in the last paragraph of
/// `html`.
fn links(html: &str) -> Vec<(&str, String)> {
    let paragraph = html.rsplit("<p>").next().unwrap_or_default();
    paragraph
        .split("<a ")
        .skip(1)
        .map(|link| {
            let (_, address) = link.split_once("href=\"").expect("an address");
            let (address, rest) = address.split_once('"').expect("its end");
            let (_, place) = address.split_once('#').expect("a place in a page");
            let (_, inner) = rest.split_once('>').expect("the end of the tag");
            let (inner, _) = inner.split_once("</a>").expect("the end of the link");
            let pieces = inner.split('<').enumerate();
            let text = pieces.map(|(at, piece)| match at {
                0 => piece,
                _ => piece.split_once('>').map_or("", |(_, text)| text),
            });
            (place, text.collect())
        })
        .collect()
}

/// The links of `source`, the text of the page `path` beside `reqs.md`, or on the
/// page itself when `path` is that one.
fn assert_shown(path: &str, source: &str, expected: &[(&str, &str)]) {
    // Given
    let schema: EntitySchema = load_schema(SCHEMA, &NoReservedNames).expect("a schema");
    let config = "[myst]\nenable_extensions = [\"attrs_inline\"]\n";
    let config = load_parser_config(config).expect("a configuration");
    let ctx = ParseCtx::default()
        .with_schema(&schema)
        .with_parser_config(&config);
    let page = if path == "reqs.md" {
        format!("{REQUIREMENTS}\n{source}\n")
    } else {
        format!("{source}\n")
    };
    let documents: Vec<Document> = [("reqs.md", REQUIREMENTS), (path, &page)]
        .into_iter()
        .skip(usize::from(path == "reqs.md"))
        .map(|(path, text)| rinx_parser::parse(path, text, &ctx).document)
        .collect();
    let built = build_project_index_reporting(&documents, &IndexSettings::new("reqs"), &schema);

    // When
    let document = documents.last().expect("a page");
    let output = rinx_renderer::render_with_assets(
        document,
        &built.index,
        path,
        &SiteConfig::default(),
        &EmbeddedAssets::new(),
        &schema,
        &EntityTemplates::new(),
    );

    // Then
    let found = links(&output.html);
    let found: Vec<_> = found
        .iter()
        .map(|(to, text)| (*to, text.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
    assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
}

#[test]
fn test_every_link_of_markdown_shows_what_the_role_shows() {
    for source in [
        "{req}`REQ_A` {req}`REQ_b`",
        "{ref}`REQ_A` {ref}`REQ_b`",
        "{any}`REQ_A` {any}`REQ_b`",
        "[](#REQ_A) [](#REQ_b)",
        "[](#req_a) [](#req_b)",
        "[](reqs.md#REQ_A) [](reqs.md#REQ_b)",
        "[](#entity-REQ_A) [](#entity-REQ_b)",
        "[](reqs.md#entity-REQ_A) [](reqs.md#entity-REQ_b)",
        "<project:#REQ_A> <project:#REQ_b>",
        "<project:reqs.md#REQ_A> <project:reqs.md#REQ_b>",
        "[](#REQ_A){.wide} [](#REQ_b){.wide}",
        "[][a] [][b]\n\n[a]: #REQ_A\n[b]: reqs.md#REQ_b",
    ] {
        assert_shown("reqs.md", source, &[TITLED, UNTITLED]);
    }
}

#[test]
fn test_a_link_shows_the_same_on_another_page() {
    for (path, source) in [
        ("page.md", "{req}`REQ_A` {req}`REQ_b`"),
        ("page.md", "[](#REQ_A) [](#REQ_b)"),
        ("page.md", "[](reqs.md#REQ_A) <project:reqs.md#REQ_b>"),
        (
            "page.md",
            "[](reqs.md#entity-REQ_A) [](reqs.md#entity-REQ_b)",
        ),
        ("page.rst", ":req:`REQ_A` :req:`REQ_b`"),
        ("page.rst", ":ref:`REQ_A` :ref:`REQ_b`"),
        ("page.rst", ":any:`REQ_A` :any:`REQ_b`"),
    ] {
        assert_shown(path, source, &[TITLED, UNTITLED]);
    }
}

#[test]
fn test_another_name_of_an_entity_shows_the_same() {
    let entity = ".. req:: The lid\n   :id: REQ_C\n\n.. _lid: REQ_C_\n\n";
    for reference in [":ref:`lid`", ":any:`lid`"] {
        let source = format!("{entity}{reference}");
        assert_shown("page.rst", &source, &[("entity-REQ_C", "The lid")]);
    }
}

#[test]
fn test_a_text_of_its_own_wins() {
    let expected = [(TITLED.0, "the lid"), (UNTITLED.0, "it")];
    for source in [
        "[the lid](#REQ_A) [it](reqs.md#REQ_b)",
        "[the lid][] [it][]\n\n[the lid]: #REQ_A\n[it]: #REQ_b",
        "{ref}`the lid <REQ_A>` {any}`it <REQ_b>`",
    ] {
        assert_shown("reqs.md", source, &expected);
    }
}
