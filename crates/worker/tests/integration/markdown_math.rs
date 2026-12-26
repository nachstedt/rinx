//! Math between dollar signs, from the Markdown to the page: it is numbered,
//! linked and reported as that of the directive and the role, in either format.

use rinx_analyzer::{IndexSettings, build_project_index_reporting, report_duplicate_definitions};
use rinx_ast::{Diagnostic, Document, retain_reportable};
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, load_parser_config};

/// The documents `sources`, each a path and a text, read with the extensions
/// about math, written to an `.ast` and read back.
fn documents(sources: &[(&str, &str)]) -> Vec<Document> {
    let config =
        "[myst]\nenable_extensions = [\"amsmath\", \"dollarmath\"]\ndmath_double_inline = true\n";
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
fn test_a_labelled_equation_with_its_own_environment_is_numbered_in_either_format() {
    // Given
    let body = ":label: raw\n:nowrap:\n\n\\begin{align}\na\n\\end{align}\n";
    let markdown = format!("```{{math}}\n{body}```\n\n$$b$$ (last)\n\n{{eq}}`raw` [](#raw)\n");
    let rst = format!(
        ".. math::\n   {}\n\n.. math:: b\n   :label: last\n\n:eq:`raw` :any:`raw`\n",
        body.trim_end().replace('\n', "\n   ")
    );

    for (path, source) in [("a.md", markdown), ("a.rst", rst)] {
        // When
        let (pages, found) = site(&[(path, &source)]);

        // Then — the environment writes no number of its own
        assert_eq!(found, Vec::<String>::new());
        let texts = links(&pages[0]).into_iter().map(|(_, text)| text);
        assert_eq!(texts.collect::<Vec<_>>(), ["(1)", "(1)"], "{path}");
        assert!(pages[0].contains("id=\"equation-raw\""), "{}", pages[0]);
        let number = "<span class=\"eqno\">(2)<a class=\"headerlink\" href=\"#equation-last\"";
        assert!(pages[0].contains(number), "{}", pages[0]);
        assert_eq!(pages[0].matches("(1)").count(), 3, "{}", pages[0]);
    }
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
fn test_the_name_of_an_equation_is_a_target_of_ref_and_eq_in_either_format() {
    // Given — a `:name:` alone, and one beside a `:label:`
    let markdown = "```{math}\n:name: one\n\nx\n```\n\n```{math}\n:label: two\n:name: the two\n\ny\n```\n\n\
                    {ref}`T <one>` {ref}`T <the two>` {eq}`one` {eq}`two` {any}`one` [](#one)\n";
    let rst = ".. math:: x\n   :name: one\n\n.. math:: y\n   :label: two\n   :name: the two\n\n\
               :ref:`T <one>` :ref:`T <the two>` :eq:`one` :eq:`two` :any:`one`\n";

    for (path, source) in [("a.md", markdown), ("a.rst", rst)] {
        // When
        let (pages, found) = site(&[(path, source)]);

        // Then — the element has the name's id, and the equation's within it
        assert_eq!(found, Vec::<String>::new(), "{path}");
        for (id, label) in [("one", "one"), ("the-two", "two")] {
            let start = format!(
                "<div class=\"math notranslate nohighlight\" id=\"{id}\">\n\
                 <span id=\"equation-{label}\"></span><span class=\"eqno\">"
            );
            assert!(pages[0].contains(&start), "{}", pages[0]);
            let link = format!("<a href=\"a.html#{id}\">T</a>");
            assert!(pages[0].contains(&link), "{}", pages[0]);
        }
        let texts: Vec<&str> = links(&pages[0]).into_iter().map(|(_, text)| text).collect();
        let expected = ["(1)", "(2)", "(1)", "(1)"];
        assert_eq!(texts, expected[..texts.len()], "{path}");
        assert_eq!(texts.len(), if path == "a.md" { 4 } else { 3 });
    }
}

#[test]
fn test_an_equation_whose_name_and_label_are_alike_is_one_thing() {
    // Given
    let markdown = "```{math}\n:label: same\n:name: same\n\nz\n```\n\n{any}`same` [](#same)\n";
    let rst = ".. math:: z\n   :label: same\n   :name: same\n\n:any:`same`\n";

    for (path, source, shown) in [("a.md", markdown, 2), ("a.rst", rst, 1)] {
        // When
        let (pages, found) = site(&[(path, source)]);

        // Then
        assert_eq!(found, Vec::<String>::new(), "{path}");
        let texts: Vec<&str> = links(&pages[0]).into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts, vec!["(1)"; shown], "{path}");
    }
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

#[test]
fn test_environments_and_labelled_equations_are_counted_together() {
    // Given — one in a note, and those that have no number
    let markdown = "\\begin{align}\na &= b \\\\\nc &= d\n\\end{align}\n\n\
                    \\begin{gather*}\nx\n\\end{gather*}\n\n$$y$$\n\n\
                    ```{note}\n\\begin{equation}\nz\n\\end{equation}\n```\n\n\
                    $$w$$ (last)\n\n{eq}`last`\n";

    // When
    let (pages, found) = site(&[("a.md", markdown)]);

    // Then
    assert_eq!(found, Vec::<String>::new());
    assert_eq!(links(&pages[0]), [("a.html#equation-last", "(3)")]);
    let start = |id: &str| {
        let class = "math notranslate nohighlight";
        format!("<div class=\"{class}{id}\">\n<span class=\"eqno\">")
    };
    assert!(pages[0].starts_with(&start(" amsmath\" id=\"equation-0")));
    assert!(pages[0].contains(&start(" amsmath\" id=\"equation-1")));
    assert!(pages[0].contains(&start("\" id=\"equation-last")));
    for number in ["(1)", "(2)"] {
        assert_eq!(pages[0].matches(number).count(), 1, "{}", pages[0]);
    }
}

#[test]
fn test_every_environment_is_drawn_or_reported_where_it_is_written() {
    // Given
    let names = "equation multline gather align alignat flalign matrix pmatrix bmatrix Bmatrix \
                 vmatrix Vmatrix eqnarray";
    let mut lacking = Vec::new();

    for name in names
        .split(' ')
        .flat_map(|name| [name.to_string(), format!("{name}*")])
    {
        // When
        let columns = if name.starts_with("alignat") {
            "{1}"
        } else {
            ""
        };
        let markdown = format!("a\n\n  \\begin{{{name}}}{columns}\n  x\n  \\end{{{name}}}\n");
        let rst = format!(
            ":orphan:\n\n.. math::\n   :nowrap:\n\n   \\begin{{{name}}}{columns}\n   x\n   \\end{{{name}}}\n"
        );
        let (pages, found) = site(&[("a.md", &markdown), ("b.rst", &rst)]);

        // Then — as in reStructuredText
        assert_eq!(
            pages[0].contains("<math display=\"block\">"),
            found.is_empty()
        );
        if !found.is_empty() {
            assert_eq!(
                found,
                ["math.invalid-latex 3:3", "math.invalid-latex 6:4"],
                "{name}"
            );
            assert!(
                pages[0].contains(&format!("\\begin{{{name}}}")),
                "{}",
                pages[0]
            );
            lacking.push(name);
        }
    }

    let expected = "alignat alignat* flalign flalign* matrix* pmatrix* bmatrix* Bmatrix* \
                    vmatrix* Vmatrix* eqnarray eqnarray*";
    assert_eq!(lacking.join(" "), expected);
}

#[test]
fn test_a_faulty_formula_is_shown_as_written_in_either_format() {
    // Given formulas that rinx aligns
    let sources = [
        (
            "a.md",
            "$$\na \\\\ \\nonesuch\n$$\n\nx $$b \\\\ \\nonesuch$$\n",
        ),
        ("b.rst", ".. math::\n\n   a \\\\ \\nonesuch\n"),
    ];

    // When
    let (pages, found) = site(&sources);

    // Then
    let invalid = found
        .iter()
        .filter(|found| found.starts_with("math.invalid-latex"));
    assert_eq!(invalid.count(), 3, "{found:?}");
    let a = r"<code>a \\ \nonesuch</code>";
    assert!(pages[0].contains(a), "{}", pages[0]);
    assert!(
        pages[0].contains(r"<code>b \\ \nonesuch</code>"),
        "{}",
        pages[0]
    );
    assert!(pages[1].contains(a), "{}", pages[1]);
}

#[test]
fn test_a_reference_to_a_label_of_another_formula_is_reported_in_either_format() {
    // Given — `x` has its label in another formula, `y` in none, `z` in its own
    let align = "\\begin{align}\na \\label{x} \\\\\nb\n\\end{align}";
    let own = "\\begin{align}\nc \\tag{7} \\label{z} \\\\\n\\eqref{z}\n\\end{align}";
    let markdown = format!(
        "{align}\n\n{own}\n\na $\\eqref{{x}}$ and $$b \\eqref{{y}}$$\n\n\
         ```{{math}}\n\\eqref{{x}}\n```\n\n% noqa: link.broken-eq\n{{math}}`\\eqref{{x}}`\n"
    );
    let directive = |body: &str| {
        let body = body.replace('\n', "\n   ");
        format!(".. math::\n   :nowrap:\n\n   {body}\n\n")
    };
    let rst = format!(
        ":orphan:\n\n{}{}a :math:`\\eqref{{x}}`\n\n.. math:: \\eqref{{y}}\n\n\
         .. noqa: link.broken-eq\n\n:math:`\\eqref{{x}}`\n",
        directive(align),
        directive(own)
    );

    // When
    let (pages, found) = site(&[("a.md", &markdown), ("b.rst", &rst)]);

    // Then
    let places = ["11:3", "11:19", "14:1", "19:3", "21:11"];
    assert_eq!(found, places.map(|at| format!("link.broken-eq {at}")));
    let broken = "<mtext><a href=\"#\" class=\"broken-link\">(??)</a></mtext>";
    for (page, count) in pages.iter().zip([4, 3]) {
        assert_eq!(page.matches(broken).count(), count, "{page}");
        assert_eq!(page.matches("(??)").count(), count, "{page}");
        assert!(page.contains("<a href=\"#z\">(7)</a>"), "{page}");
    }
}
