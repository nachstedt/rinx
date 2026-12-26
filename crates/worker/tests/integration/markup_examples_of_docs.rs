//! Both sources of each `.. markup-example::` in `docs/` give the result the
//! page shows.
//!
//! The parser reports a pair that differs, but only as a warning, and one that a
//! `.. noqa:` can silence. Here it is an error either way.

use std::path::Path;

use rinx_ast::DiagnosticCode;
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::{DefaultRole, ParseCtx, ParserConfig, load_parser_config};

use crate::ast_round_trip::{DiskFiles, corpus, repository_root};

/// What the library of a page says about how to read it.
#[derive(Default)]
struct LibrarySettings {
    schema: EntitySchema,
    config: ParserConfig,
    default_role: DefaultRole,
}

/// The settings of the library of `page`: the `rinx_parser.toml` and the
/// `entities.toml` in its folder, which is where the libraries of `docs/` have
/// them, and the one `default_role` that a `BUILD.bazel` sets.
fn settings_of(page: &Path) -> LibrarySettings {
    let beside = |name| std::fs::read_to_string(page.with_file_name(name)).unwrap_or_default();
    let schema = load_schema(&beside("entities.toml"), &NoReservedNames).expect("a schema");
    let config = load_parser_config(&beside("rinx_parser.toml")).expect("a configuration");
    let default_role = if page.ends_with("default_role/configured.rst") {
        DefaultRole::parse("any", &ParseCtx::default()).expect("a role")
    } else {
        DefaultRole::default()
    };
    LibrarySettings {
        schema,
        config,
        default_role,
    }
}

/// Where in `text`, the content of `page`, an example has two sources with
/// different results, each as `page:line: message`.
fn differing_examples(page: &Path, text: &str, settings: &LibrarySettings) -> Vec<String> {
    let files = DiskFiles::beside(page);
    let ctx = ParseCtx::new(rinx_ast::Domain::Py, &files)
        .with_schema(&settings.schema)
        .with_parser_config(&settings.config)
        .with_default_role(&settings.default_role);
    let path = page.to_string_lossy();
    let document = rinx_parser::parse(&path, text, &ctx).document;
    document
        .diagnostics
        .iter()
        .filter(|found| found.code == DiagnosticCode::MarkupExampleResultsDiffer)
        .map(|found| {
            let line = found.span.map_or(0, |span| span.start.line);
            format!("{path}:{line}: {}", found.message)
        })
        .collect()
}

#[test]
fn test_settings_are_those_of_the_library_of_the_page() {
    // Given
    let docs = repository_root().join("docs");

    // When
    let entities = settings_of(&docs.join("entities/index.rst"));
    let markdown = settings_of(&docs.join("features/markdown/index.md"));
    let any = settings_of(&docs.join("features/text/default_role/configured.rst"));
    let plain = settings_of(&docs.join("features/text/lists.rst"));

    // Then
    assert_ne!(entities.schema, plain.schema);
    assert_ne!(markdown.config, plain.config);
    assert_ne!(any.default_role, plain.default_role);
}

#[test]
fn test_a_wrong_source_is_found_with_its_page_and_line_also_when_silenced() {
    // Given
    let text = "a\n\n.. noqa: markup-example.results-differ\n\n.. markup-example::\n\n   \
                .. rst-example::\n\n      *b*\n\n   .. myst-example::\n\n      **b**\n";

    // When
    let differing = differing_examples(Path::new("a.rst"), text, &LibrarySettings::default());

    // Then
    assert_eq!(differing.len(), 1, "{differing:?}");
    assert!(differing[0].starts_with("a.rst:"), "{differing:?}");
    assert!(!differing[0].starts_with("a.rst:0:"), "{differing:?}");
}

#[test]
fn test_both_sources_of_every_example_in_the_docs_have_the_same_result() {
    // Given
    let docs = repository_root().join("docs");
    let mut pages = corpus(&repository_root());
    pages.retain(|page| page.starts_with(&docs));
    assert!(pages.len() > 50, "found only {pages:?}");

    // When
    let differing: Vec<String> = pages
        .iter()
        .flat_map(|page| {
            let text = std::fs::read_to_string(page).expect("a readable page");
            differing_examples(page, &text, &settings_of(page))
        })
        .collect();

    // Then
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}
