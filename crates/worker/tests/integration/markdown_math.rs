//! Math between dollar signs, from the Markdown to the page: it is numbered,
//! linked and reported as that of the directive and the role, in either format.

use rinx_analyzer::{IndexSettings, build_project_index_reporting, report_duplicate_definitions};
use rinx_ast::{Diagnostic, Document, retain_reportable};
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, load_parser_config};

/// The documents `sources`, each a path and a text, read with the extensions
/// about math, written to an `.ast` and read back.
fn documents(sources: &[(&str, &str)]) -> Vec<Document> {
    let config = "[myst]\nenable_extensions = [\"dollarmath\"]\ndmath_double_inline = true\n";
    let config = load_parser_config(config).expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let read = |(path, source): &(&str, &str)| {
        let parsed = rinx_parser::parse(path, source, &ctx);
        let mut document = parsed.document;
        let duplicates = report_duplicate_definitions(&document, &parsed.source_map);
        document.diagnostics.extend(duplicates);
        let json = serde_json::to_string(&document).expect("the document serializes");
        serde_json::from_str(&json).expect("the `.ast` deserializes")
    };
    sources.iter().map(read).collect()
}

/// The page of each of `sources`, and the code, line and column of all that is
/// reported about them.
fn site(sources: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let documents = documents(sources);
    let settings = IndexSettings::new("a");
    let built = build_project_index_reporting(&documents, &settings, &EntitySchema::default());
    let mut found = Vec::new();
    let mut pages = Vec::new();
    for document in &documents {
        let output = rinx_renderer::render(document, &built.index, &document.path);
        let about_it = built.diagnostics.iter();
        let about_it = about_it.filter(|found| found.source_path == document.path);
        let mut diagnostics = document.diagnostics.clone();
        diagnostics.extend(about_it.flat_map(|found| found.diagnostics.clone()));
        diagnostics.extend(output.diagnostics());
        found.extend(retain_reportable(&diagnostics, &document.suppressions).map(shown));
        pages.push(output.html);
    }
    (pages, found)
}

/// The code of `diagnostic` and its line and column if it is about a place.
fn shown(diagnostic: &Diagnostic) -> String {
    let start = diagnostic.span.map(|span| span.start);
    let place = start.map(|start| format!(" {}:{}", start.line, start.column));
    diagnostic.code.as_str().to_string() + &place.unwrap_or_default()
}

/// The text of each link of `page` to an equation, and where it leads.
fn links(page: &str) -> Vec<(&str, &str)> {
    let links = page.split("class=\"reference internal\" href=\"").skip(1);
    links
        .map(|link| {
            let (address, rest) = link.split_once('"').expect("an address");
            let (_, text) = rest.split_once("eqno\">").expect("a number");
            (address, text.split_once('<').expect("its end").0)
        })
        .collect()
}

#[test]
fn test_equations_are_linked_from_and_to_either_format() {
    // Given
    let markdown = "$$x$$ (My  eq)\n\n$$\ny\n$$\n\n```{math}\n:label: two\nz\n```\n\n\
                    {eq}`my-eq` [](#two) {eq}`three` [](#three)\n";
    let rst = ":orphan:\n\n.. math:: x\n   :label: three\n\n:eq:`my-eq` :any:`two`\n";

    // When
    let (pages, found) = site(&[("a.md", markdown), ("b.rst", rst)]);

    // Then
    assert_eq!(found, Vec::<String>::new());
    let (one, two) = ("a.html#equation-my-eq", "a.html#equation-two");
    let three = "b.html#equation-three";
    let expected = [
        (one, "(1)"),
        ("#equation-two", "(2)"),
        (three, "(1)"),
        (three, "(1)"),
    ];
    assert_eq!(links(&pages[0]), expected);
    assert_eq!(links(&pages[1]), [(one, "(1)"), (two, "(2)")]);
    assert_eq!(pages[0].matches("<math display=\"block\">").count(), 3);
}

#[test]
fn test_a_link_to_an_equation_shows_the_text_of_its_own() {
    // Given / When
    let (pages, found) = site(&[("a.md", "$$x$$ (one)\n\n[that *one*](#one)\n")]);

    // Then
    assert_eq!(found, Vec::<String>::new());
    let link = "href=\"#equation-one\">that <em>one</em></a>";
    assert!(pages[0].contains(link), "{}", pages[0]);
}

#[test]
fn test_a_label_given_twice_is_reported_in_either_format() {
    // Given
    let markdown = "> $$x$$ (a)\n\n$$\ny\n$$ (A)\n\n% noqa: math.duplicate-label\n$$z$$ (a)\n";
    let rst = ":orphan:\n\n.. math:: x\n   :label: a\n";

    // When
    let (_, found) = site(&[("a.md", markdown), ("b.rst", rst)]);

    // Then
    assert_eq!(
        found,
        [
            "math.duplicate-label 5:5",
            "math.duplicate-label",
            "math.duplicate-label"
        ]
    );
}

#[test]
fn test_what_cannot_be_drawn_is_reported_where_it_is_written() {
    // Given
    let markdown = "é $\\nonesuch$ and $a\n\\frac{1$\n\n- $$\n\n  \\nonesuch\n  $$\n\n\
                    % noqa: math.invalid-latex\n$$\\nonesuch$$\n\n# $\\nonesuch$\n";

    // When
    let (pages, found) = site(&[("a.md", markdown)]);

    // Then
    let places = ["1:3", "1:19", "6:3", "12:3"].map(|at| format!("math.invalid-latex {at}"));
    assert_eq!(found, places);
    assert_eq!(pages[0].matches("math-error").count(), 5, "{}", pages[0]);
}

#[test]
fn test_math_of_two_dollars_stands_on_its_own_within_a_text() {
    // Given / When
    let (pages, found) = site(&[("a.md", "a $$b \\\\ c$$ *$d$*\n")]);

    // Then
    assert_eq!(found, Vec::<String>::new());
    let class = "<span class=\"math notranslate nohighlight\">";
    let display = format!("<p>a {class}<math display=\"block\"><semantics><mtable");
    assert!(pages[0].starts_with(&display), "{}", pages[0]);
    assert!(
        pages[0].contains(&format!("<em>{class}<math>")),
        "{}",
        pages[0]
    );
}

#[test]
fn test_math_in_a_title_is_in_its_text_but_not_in_its_slug() {
    // Given
    let settings = "---\nmyst: {heading_anchors: 1, enable_extensions: [dollarmath]}\n---\n";
    let source = format!("{settings}# On $x^2$ and\n\n[](#on--and)\n");
    let documents = documents(&[("a.md", &source)]);

    // When
    let index = build_project_index_reporting(
        &documents,
        &IndexSettings::new("a"),
        &EntitySchema::default(),
    )
    .index;
    let output = rinx_renderer::render(&documents[0], &index, "a.md");

    // Then
    assert_eq!(index.document_title("a.md"), Some("On x^2 and"));
    assert!(output.html.contains("id=\"on-x-2-and\""), "{}", output.html);
    assert_eq!(output.diagnostics(), []);
}
