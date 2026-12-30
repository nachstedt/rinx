//! What counts as a difference between the two sources of a
//! `.. markup-example::`, read as an author writes them.

use rinx_ast::{DiagnosticCode, Domain};

use crate::{ParseCtx, RejectParseFiles, load_entity_schema, parse};

const SCHEMA: &str = r#"
[[entity_type]]
name = "req"
argument = { fields = ["title"] }
id = { prefix = "REQ_" }
[[entity_type.attribute]]
name = "title"
type = "string"

[[entity_type]]
name = "test-case"
argument = { fields = ["title"] }
[[entity_type.attribute]]
name = "title"
type = "string"
"#;

/// What is said to differ between `rst` and `myst`, if anything, in a page of
/// reStructuredText that starts with `above`.
fn difference_below(above: &str, rst: &str, myst: &str) -> Option<String> {
    let indented = |text: &str| {
        let lines = text.lines().map(|line| format!("      {line}\n"));
        lines.collect::<String>()
    };
    let page = format!(
        "{above}.. markup-example::\n\n   .. rst-example::\n\n{}\n   .. myst-example::\n\n{}\n",
        indented(rst),
        indented(myst)
    );
    difference_in("test.rst", &page)
}

/// What the page `text` says to differ in its one pair, if anything.
fn difference_in(path: &str, text: &str) -> Option<String> {
    let schema = load_entity_schema(SCHEMA).expect("a schema");
    let ctx = ParseCtx::new(Domain::Py, &RejectParseFiles).with_schema(&schema);
    let document = parse(path, text, &ctx).document;
    let mut found = document.diagnostics.into_iter();
    let found = found.find(|it| it.code == DiagnosticCode::MarkupExampleResultsDiffer)?;
    let (_, words) = found.message.split_once("the Markdown gives ")?;
    Some(words.to_string())
}

fn difference(rst: &str, myst: &str) -> Option<String> {
    difference_below("", rst, myst)
}

#[test]
fn test_entities_without_an_id_are_equal() {
    for name in ["req", "test-case"] {
        // Given
        let rst = format!(".. {name}:: Ripe\n\n   Pick *apples*.");
        let myst = format!("```{{{name}}} Ripe\nPick *apples*.\n```");
        let other = myst.replace("apples", "pears");

        // When / Then
        assert_eq!(difference(&rst, &myst), None, "{name}");
        assert!(difference(&rst, &other).is_some(), "{name}");
    }
}

#[test]
fn test_a_diagram_in_an_entity_without_an_id_is_equal() {
    // Given what keeps the id of the entity around it
    let rst = ".. test-case:: Ripe\n\n   .. uml::\n\n      a -> b";
    let myst = "````{test-case} Ripe\n```{uml}\na -> b\n```\n````";

    // When / Then
    assert_eq!(difference(rst, myst), None);
}

#[test]
fn test_an_id_that_is_written_counts() {
    // Given
    let rst = ".. req:: Ripe\n   :id: req-1";

    // When / Then
    let same = difference(rst, "```{req} Ripe\n:id: req-1\n```");
    let other = difference(rst, "```{req} Ripe\n:id: req-2\n```");
    let none = difference(rst, "```{req} Ripe\n```");
    assert_eq!(same, None);
    assert!(other.is_some_and(|words| words.contains("req-2")));
    assert!(none.is_some());
}

#[test]
fn test_what_looks_like_an_id_counts_in_a_text() {
    for (rst, myst) in [
        ("See ``req-1``.", "See `req-2`."),
        ("See req-0a1b2c3d.", "See req-ffffffff."),
        (":ref:`req-1`", "{ref}`req-2`"),
        (
            ".. note:: a\n   :name: req-1",
            "```{note} a\n:name: req-2\n```",
        ),
        (
            "=  =\na  b\n=  =\n1  REQ_req-1\n=  =",
            "| a | b |\n|---|---|\n| 1 | REQ_req-2 |",
        ),
    ] {
        // Given / When / Then
        assert!(difference(rst, myst).is_some(), "{rst}");
    }
}

#[test]
fn test_comments_do_not_count() {
    // Given
    let table = |cell: &str| format!(".. list-table::\n\n   * - {cell}");

    // When / Then
    assert_eq!(difference("a\n\n.. c\n\nb", "a\n\nb"), None);
    assert_eq!(difference("- a", "- a\n\n  % c"), None);
    assert_eq!(difference("a\n\n.. c", "a\n\n% d\n\n% e"), None);
    assert_eq!(
        difference(&table("a\n\n       .. c"), "```{list-table}\n* - a\n```"),
        None
    );
}

#[test]
fn test_every_way_to_give_a_link_its_address_is_equal() {
    for (rst, myst) in [
        ("a__\n\n__ https://q", "[a](https://q)"),
        ("`<https://q>`_", "<https://q>"),
        ("`<https://q>`_", "[https://q](https://q)"),
        ("a__\n\n.. __: https://q", "[a](https://q)"),
        (
            "`a b`__ and c__\n\n__ https://1\n__ https://2",
            "[a b](https://1) and [c](https://2)",
        ),
        ("a__\n\n.. __: b_\n.. _b: https://q", "[a](https://q)"),
        (
            "`a <https://q>`_ and a_",
            "[a](https://q) and [a](https://q)",
        ),
        ("`a <b_>`_\n\n.. _b: https://q", "[a](https://q)"),
        ("`a <b_>`__\n\n.. _b: https://q", "[a](https://q)"),
        ("a_\n\n.. _a: b_\n.. _b: https://q", "[a](https://q)"),
        ("a_\n\n.. _a:\n.. _b: https://q", "[a](https://q)"),
        ("a_\n\n.. _a: https://q\n.. _A: https://q", "[a](https://q)"),
        (
            "a__\n\n- .. __: https://q\n  \n  b",
            "[a](https://q)\n\n- b",
        ),
        ("`a <https://q/é>`_", "[a](https://q/é)"),
    ] {
        // Given / When / Then
        assert_eq!(difference(rst, myst), None, "{rst}");
    }
}

#[test]
fn test_a_link_without_one_address_stays_as_it_is() {
    for rst in [
        "a_\n\n.. _a: https://q\n.. _a: https://r",
        "a_\n\n.. _a: https://r\n.. _a: https://q",
        "a_\n\n.. _a: b_\n.. _b: a_",
        "a_",
        "a__",
        "a__\n\n.. __:",
    ] {
        // Given / When / Then
        assert!(difference(rst, "[a](https://q)").is_some(), "{rst}");
    }
    // An address that is its own text is still another address.
    assert!(difference("`<https://q>`_", "<https://r>").is_some());
    // One defined above the pair, too.
    let above = ".. _a: https://q\n\n";
    assert!(difference_below(above, "a_", "[a](https://q)").is_some());
}

#[test]
fn test_what_one_has_and_the_other_lacks_is_named() {
    // Given
    let grid = "== ==\na  b\n== ==\n1  2\n== ==";

    // When
    let words = difference(grid, "| a | b |\n|:--|---|\n| 1 | 2 |");

    // Then
    let expected = "`align` \"left\", but the reStructuredText nothing";
    assert_eq!(words.as_deref(), Some(expected));
}

#[test]
fn test_the_markdown_knows_the_link_definitions_of_its_page() {
    // Given
    let page = "[k]: https://k\n\n`````{markup-example}\n````{rst-example}\n`k <https://k>`_\n````\n````{myst-example}\n[k]\n````\n`````\n";

    // When / Then
    assert_eq!(difference_in("test.md", page), None);
}

#[test]
fn test_an_ignored_role_is_a_part_of_the_text_around_it() {
    // Given
    let config = crate::load_parser_config("ignored_roles = [\"issue\"]").expect("a config");
    let ctx = ParseCtx::new(Domain::Py, &RejectParseFiles).with_parser_config(&config);
    let page = ".. markup-example::\n\n   .. rst-example::\n\n      In :issue:`4`, *a*.\n\n   \
                .. myst-example::\n\n      In {issue}`4`, *a*.\n";

    // When
    let document = parse("test.rst", page, &ctx).document;

    // Then
    assert_eq!(document.diagnostics, []);
}

#[test]
fn test_the_same_mistake_in_both_is_equal() {
    for (rst, myst) in [
        (
            ".. x::\n\n   .. note:: a",
            "````{x}\n```{note} a\n```\n````",
        ),
        (
            ".. x::\n\n   .. y::\n\n      .. note:: a",
            "`````{x}\n````{y}\n```{note} a\n```\n````\n`````",
        ),
        (
            ".. grid::\n\n   .. x::\n\n      .. note:: a",
            "`````{grid}\n````{x}\n```{note} a\n```\n````\n`````",
        ),
        (
            ".. x::\n\n   .. c\n\n   `a <https://q>`_ :nope:`b`",
            "```{x}\n[a](https://q) {nope}`b`\n```",
        ),
        (".. x:: a :nope:`b`", "~~~{x} a {nope}`b`\n~~~"),
        (".. x::\n   :a: b\n\n   c", "```{x}\n:a: b\nc\n```"),
        (
            ".. x::\n   :a: b\n\n   .. note:: c",
            "````{x}\n---\na: b\n---\n```{note} c\n```\n````",
        ),
        (
            ".. list-table:: a :nope:`b`\n\n   c",
            "~~~{list-table} a {nope}`b`\nc\n~~~",
        ),
        (
            ".. glossary::\n\n   a :nope:`b`\n      c",
            "```{glossary}\na {nope}`b`\n  c\n```",
        ),
    ] {
        // Given / When / Then
        assert_eq!(difference(rst, myst), None, "{rst}");
    }
}

#[test]
fn test_what_an_unknown_directive_says_counts() {
    for (rst, myst, words) in [
        (
            ".. x::\n\n   .. note:: a",
            "````{x}\n```{note} b\n```\n````",
            "`body` \"```{note} b\\n```\", but the reStructuredText `body` \".. note:: a\"",
        ),
        (
            ".. x::\n\n   .. y::\n\n      .. note:: a",
            "`````{x}\n````{y}\n```{note} b\n```\n````\n`````",
            "`body` \"```{note} b\\n```\", but the reStructuredText `body` \".. note:: a\"",
        ),
        (
            ".. x::\n\n   graph LR;\n     A --> B;",
            "```{x}\ngraph LR;\n  A --> C;\n```",
            "`body` \"graph LR;\\n  A --> C;\", but the reStructuredText `body` \"graph LR;\\n  A --> B;\"",
        ),
        (
            ".. x:: a",
            "```{x} b\n```",
            "`argument` \"b\", but the reStructuredText `argument` \"a\"",
        ),
        (
            ".. x::\n   :a: b\n\n   d",
            "```{x}\n:a: c\n\nd\n```",
            "`a` \"c\", but the reStructuredText `a` \"b\"",
        ),
    ] {
        // Given / When / Then
        assert_eq!(difference(rst, myst).as_deref(), Some(words), "{rst}");
    }
    assert!(difference(".. x:: a", "```{y} a\n```").is_some());
    assert!(difference(".. x::\n   :a: b", "```{x}\n:c: b\n```").is_some());
}

#[test]
fn test_what_is_read_to_compare_it_leaves_nothing_behind() {
    // Given
    let page = |rst: &str, myst: &str| {
        format!(
            ".. markup-example::\n\n   .. rst-example::\n\n      .. x::\n\n         {rst}\n\n   \
             .. myst-example::\n\n      ````{{x}}\n      {myst}\n      ````\n"
        )
    };
    let text = page(".. y:: *a", "~~~{y} \\*a\n      ~~~\n      % b");

    // When
    let parsed = parse("test.rst", &text, &ParseCtx::default());

    // Then
    let codes = parsed.document.diagnostics.iter();
    let codes: Vec<_> = codes.map(|found| found.code.as_str()).collect();
    assert!(
        codes
            .iter()
            .filter(|code| **code == "directive.unknown")
            .count()
            == 2,
        "{codes:?}"
    );
    assert!(
        !codes.contains(&"inline.unclosed-start-string"),
        "{codes:?}"
    );
}
