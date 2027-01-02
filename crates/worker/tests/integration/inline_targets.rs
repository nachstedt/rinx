//! Inline internal targets (`` _`text` ``) end to end: the text stays in its
//! sentence, carries the anchor, and is one more explicit target of its
//! document for everything that names one.

use crate::test_support::{names_of, seen};
use rinx_analyzer as analyzer;
use rinx_ast::DiagnosticCode;
use rinx_parser as parser;
use rinx_renderer as renderer;

/// What building `input` as a site of one document gives.
struct Page {
    html: String,
    /// The targets of the page's broken links.
    broken: Vec<String>,
    /// The code and line of every diagnostic the parse reports.
    reported: Vec<(DiagnosticCode, u32)>,
}

fn build(input: &str) -> Page {
    let ast = parser::parse("page.rst", input, &parser::ParseCtx::default()).document;
    let index = analyzer::analyze(&ast);
    let output = renderer::render(&ast, &index, &ast.path);
    Page {
        html: output.html,
        broken: output
            .broken_links
            .into_iter()
            .map(|link| link.target)
            .collect(),
        reported: ast
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code,
                    diagnostic.span.map_or(0, |span| span.start.line),
                )
            })
            .collect(),
    }
}

#[test]
fn test_e2e_every_kind_of_reference_reaches_an_inline_target() {
    // Given
    let input = "\
An _`inline spot` here, linked by `inline spot`_, `embedded <inline spot_>`_,
alias_, `anonymous`__, :ref:`a role <Inline Spot>` and :any:`any <inline spot>`.

.. _alias: `inline spot`_
.. __: `inline spot`_
";

    // When
    let page = build(input);

    // Then — the element Sphinx writes, and every reference on it
    assert_eq!(page.broken, Vec::<String>::new(), "{}", page.html);
    assert_eq!(page.reported, []);
    assert!(
        page.html
            .contains("An <span class=\"target\" id=\"inline-spot\">inline spot</span> here"),
        "{}",
        page.html
    );
    assert_eq!(
        page.html.matches("#inline-spot\"").count(),
        6,
        "{}",
        page.html
    );
}

#[test]
fn test_e2e_a_target_is_found_in_every_place_inline_markup_is_read() {
    // Given — one construct each, holding the target `spot`
    for container in [
        "- item _`spot`\n",
        "term _`spot`\n   Definition.\n",
        "   Quoted _`spot`.\n\n   -- _`someone`\n",
        "| line _`spot`\n",
        "-a  option _`spot`\n",
        "=====  =====\n_`spot`  b\n=====  =====\n",
        "+---------+\n| _`spot` |\n+---------+\n",
        ".. note:: Careful, _`spot`.\n",
        ".. admonition:: Title _`spot`\n\n   Body.\n",
        ".. figure:: a.png\n\n   Caption _`spot`\n",
        ".. code-block:: python\n   :caption: Caption _`spot`\n\n   x = 1\n",
        ".. table:: Title _`spot`\n\n   =  =\n   a  b\n   =  =\n",
        ".. list-table:: Title _`spot`\n\n   * - a\n",
        ".. dropdown:: Title _`spot`\n\n   Body.\n",
        ".. contents:: Title _`spot`\n",
        ".. button-link:: https://x.example\n\n   Go _`spot`\n",
        ".. entity-update:: REQ_1\n\n   Because of _`spot`.\n",
        ".. glossary::\n\n   term _`spot`\n      Definition.\n",
        "Text\n----\n\nHeading _`spot`\n---------------\n",
    ] {
        let input = format!("Page\n====\n\n{container}\nSee spot_.\n\nLast\n----\n");

        // When
        let page = build(&input);

        // Then
        assert_eq!(page.broken, Vec::<String>::new(), "{container}");
        assert_eq!(
            page.html.matches("id=\"spot\"").count(),
            1,
            "{container}: {}",
            page.html
        );
        assert!(page.html.contains("href=\"#spot\""), "{}", page.html);
    }
}

#[test]
fn test_e2e_an_inline_target_named_as_its_section_keeps_its_id() {
    // Given — docutils names the target while it reads the title, before the
    // section
    let input = "Page\n====\n\n_`Setup`\n--------\n\nSee setup_.\n";

    // When
    let page = build(input);

    // Then — the explicit target wins the reference
    assert!(
        page.html
            .contains("<h2 id=\"setup-1\"><span class=\"target\" id=\"setup\">Setup</span></h2>"),
        "{}",
        page.html
    );
    assert!(page.html.contains("<a href=\"#setup\">setup</a>"));
}

#[test]
fn test_e2e_a_name_an_inline_target_shares_is_reported_and_links_nothing() {
    // Given — twice inline, and once as a label
    for input in [
        "One _`dup`,\ntwo _`Dup`.\n\nSee dup_.\n",
        ".. _dup:\n\nTwo _`dup`.\n\nSee dup_.\n",
    ] {
        // When
        let page = build(input);

        // Then
        let line = if input.starts_with("..") { 3 } else { 2 };
        assert_eq!(
            page.reported,
            [(DiagnosticCode::TargetDuplicateName, line)],
            "{input}"
        );
        assert_eq!(page.broken, ["dup"], "{input}");
        assert_eq!(page.html.matches("id=\"dup\"").count(), 1, "{}", page.html);
    }
}

#[test]
fn test_e2e_an_inline_target_is_named_as_written_and_shown_typeset() {
    // Given
    let input = "A _`wrapped\nname -- here`, `wrapped name -- here`_.\n";

    // When
    let page = build(input);

    // Then
    assert_eq!(page.broken, Vec::<String>::new());
    assert!(
        page.html
            .contains("id=\"wrapped-name-here\">wrapped\nname \u{2013} here</span>"),
        "{}",
        page.html
    );
}

#[test]
fn test_e2e_a_substitution_cannot_define_a_target() {
    // Given — used twice, it would define the name twice
    let input = "|s| and |s|, spot_.\n\n.. |s| replace:: the _`spot`\n";

    // When
    let page = build(input);

    // Then — reported, and its text kept
    assert_eq!(page.reported, [(DiagnosticCode::SubstitutionMalformed, 3)]);
    assert!(
        page.html.contains("the spot and the spot,"),
        "{}",
        page.html
    );
    assert_eq!(page.broken, ["spot"]);
}

#[test]
fn test_e2e_an_inline_target_is_listed_in_the_inventory_data() {
    // Given
    let ast = parser::parse("page.rst", "An _`A Spot`.\n", &parser::ParseCtx::default()).document;

    // When
    let index = analyzer::analyze(&ast);

    // Then — with the anchor the page writes, and no title of its own
    let name = rinx_ast::TargetName::new("a spot");
    assert_eq!(
        names_of(&index).targets.get(&name).map(String::as_str),
        Some("page.rst")
    );
    let label = seen(&index).own_label(&name).expect("the label");
    assert_eq!(label.anchor(), "a-spot");
    assert!(!names_of(&index).target_titles.contains_key(&name));
}
