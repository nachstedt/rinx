//! The `!` in front of a role's text, end to end: every role that names
//! something of the project shows the text and looks nothing up. The texts are
//! those `sphinx-build` 9.0 shows for the same source.

use rinx_analyzer as analyzer;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::{self as parser, ParseCtx};
use rinx_renderer as renderer;

/// Each role with the element its text is shown in.
const ROLES: &[(&str, &str)] = &[
    ("ref", "span class=\"xref std std-ref\""),
    ("std:ref", "span class=\"xref std std-ref\""),
    ("external:ref", "span class=\"xref std std-ref\""),
    ("term", "span class=\"xref std std-term\""),
    ("doc", "span class=\"xref std std-doc\""),
    ("numref", "span class=\"xref std std-numref\""),
    (
        "option",
        "code class=\"xref std cmdoption docutils literal\"",
    ),
    ("eq", "code class=\"xref eq docutils literal notranslate\""),
    ("any", "code class=\"xref any docutils literal\""),
    ("c:macro", "code class=\"xref c macro docutils literal\""),
    ("req", "span class=\"xref entity\""),
    ("entity", "span class=\"xref entity\""),
];

/// The page `source`, in a file named `path`, renders as, and its broken links.
fn render(path: &str, source: &str, schema: &EntitySchema) -> (String, Vec<renderer::BrokenLink>) {
    let ctx = ParseCtx::default().with_schema(schema);
    let docs = [parser::parse(path, source, &ctx).document];
    assert!(docs[0].diagnostics.is_empty(), "{:?}", docs[0].diagnostics);
    let index = analyzer::build_project_index(&docs, path, schema);
    let output = renderer::render(&docs[0], &index, path);
    (output.html, output.broken_links)
}

#[test]
fn test_e2e_a_role_with_a_bang_shows_its_text_and_looks_nothing_up() {
    // Given
    let schema = load_schema(
        "[[entity_type]]\nname = \"req\"\n\n[[role]]\nname = \"req\"\n",
        &NoReservedNames,
    )
    .expect("a valid schema");

    for (role, element) in ROLES {
        for (path, open, close) in [("a.rst", ":", ":"), ("a.md", "{", "}")] {
            for (text, shown) in [("nowhere", "nowhere"), ("Text <b>", "Text &lt;b&gt;")] {
                // When
                let source = format!("See {open}{role}{close}`!{text}` there.\n");
                let (html, broken) = render(path, &source, &schema);

                // Then
                assert!(broken.is_empty(), "{source}: {broken:?}");
                let tag = &element[..4];
                let expected = format!("See <{element}>{shown}</{tag}> there.");
                assert!(html.contains(&expected), "{source}: {html}");
            }
        }
    }
}
