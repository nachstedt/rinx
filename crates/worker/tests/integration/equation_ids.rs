//! The `id` of a labelled equation, end to end: labels an `id` cannot tell
//! apart still name two equations, and every link to one lands on it. Sphinx
//! writes the `id` twice there, so the second equation cannot be reached.

use proptest::prelude::*;
use rinx_analyzer as analyzer;
use rinx_ast::TargetName;
use rinx_entity::EntitySchema;
use rinx_parser as parser;
use rinx_renderer as renderer;

/// The page of a site of `source` alone.
fn render(source: &str) -> renderer::RenderOutput {
    let document = parser::parse("page.rst", source, &parser::ParseCtx::default()).document;
    let documents = [document];
    let index = analyzer::build_project_index(&documents, "page.rst", &EntitySchema::empty());
    renderer::render(&documents[0], &index, "page.rst")
}

/// What stands between each `start` in `html` and the next double quote.
fn attributes<'h>(html: &'h str, start: &str) -> Vec<&'h str> {
    html.split(start)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// The `id` of each equation of `html`, in order.
fn equations(html: &str) -> Vec<&str> {
    attributes(html, "<div class=\"math notranslate nohighlight\" id=\"")
}

/// The fragment and the number of each equation reference of `html`.
fn references(html: &str) -> Vec<(&str, &str)> {
    html.split("href=\"page.html#")
        .skip(1)
        .map(|rest| {
            let (id, rest) = rest.split_once('"').unwrap();
            let (_, rest) = rest.split_once("eqno\">(").unwrap();
            (id, rest.split_once(')').unwrap().0)
        })
        .collect()
}

/// An equation labelled each of `labels`, and `below` them.
fn math(labels: &[impl AsRef<str>], below: &str) -> String {
    let blocks: Vec<String> = labels
        .iter()
        .map(|label| format!(".. math:: x\n   :label: {}\n\n", label.as_ref()))
        .collect();
    format!("{}{below}\n", blocks.concat())
}

#[test]
fn test_equations_an_id_cannot_tell_apart_are_linked_each() {
    // Given
    let source = math(&["a_b", "a b"], ":eq:`a_b` :eq:`a b` :any:`a_b` :any:`a b`");

    // When
    let output = render(&source);

    // Then
    assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
    let ids = ["equation-a-b", "equation-0"];
    assert_eq!(equations(&output.html), ids);
    assert_eq!(attributes(&output.html, "headerlink\" href=\"#"), ids);
    assert_eq!(
        references(&output.html),
        [(ids[0], "1"), (ids[1], "2"), (ids[0], "1"), (ids[1], "2")]
    );
}

#[test]
fn test_labels_nothing_is_left_of_are_numbered() {
    // Given / When
    let output = render(&math(&["公式", "公式1", "数式1", "数式", "0"], ""));

    // Then
    assert_eq!(
        equations(&output.html),
        [
            "equation-0",
            "equation-1",
            "equation-2",
            "equation-3",
            "equation-4"
        ]
    );
}

#[test]
fn test_a_section_and_a_label_give_way_to_a_numbered_equation() {
    // Given
    let above = "Equation 0\n==========\n\n.. _equation 0:\n\nText.\n\n";
    let source = format!("{above}{}", math(&["a_b", "a b"], ":ref:`x <equation 0>`"));

    // When
    let output = render(&source);

    // Then
    assert_eq!(equations(&output.html), ["equation-a-b", "equation-0"]);
    assert!(output.html.contains("<h1 id=\"equation-0-1\">"));
    assert!(output.html.contains("href=\"page.html#equation-0-2\""));
}

#[test]
fn test_a_label_given_to_two_equations_has_one_id_and_no_link() {
    // Given
    let source = math(&["a_b", "a b", "a_b"], ":eq:`a_b` :eq:`a b`");

    // When
    let output = render(&source);

    // Then — the last block carries neither id nor number
    assert_eq!(equations(&output.html), ["equation-a-b", "equation-0"]);
    assert_eq!(references(&output.html), [("equation-0", "2")]);
    assert_eq!(output.broken_links.len(), 1);
}

/// Labels dense in what an id drops, folds or replaces, no two of them one
/// name.
fn labels() -> impl Strategy<Value = Vec<String>> {
    let character = proptest::sample::select(vec![
        'a', 'b', 'A', 'é', '0', '1', '_', '-', '.', ':', '+', ' ', '公', '式',
    ]);
    let label = proptest::collection::vec(character, 1..5)
        .prop_map(|characters| String::from_iter(characters).trim().to_string())
        .prop_filter("a label is not empty", |label| !label.is_empty());
    proptest::collection::vec(label, 1..12).prop_map(|mut labels| {
        let mut seen = std::collections::BTreeSet::new();
        labels.retain(|label| seen.insert(TargetName::new(label)));
        labels
    })
}

proptest! {
    #[test]
    fn test_every_reference_lands_on_its_own_equation(labels in labels()) {
        // Given — references in the opposite order, below sections wanting
        // the ids of equations
        let roles: Vec<String> = labels
            .iter()
            .rev()
            .map(|label| format!(":eq:`{label}`"))
            .collect();
        let source = format!(
            "Equation 0\n==========\n\nEquation a\n==========\n\n{}",
            math(&labels, &roles.join(" "))
        );

        // When
        let output = render(&source);

        // Then
        prop_assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
        let ids = equations(&output.html);
        prop_assert_eq!(ids.len(), labels.len());
        let expected: Vec<(&str, String)> = ids
            .iter()
            .enumerate()
            .map(|(position, id)| (*id, (position + 1).to_string()))
            .rev()
            .collect();
        let found: Vec<(&str, String)> = references(&output.html)
            .into_iter()
            .map(|(id, number)| (id, number.to_string()))
            .collect();
        prop_assert_eq!(found, expected);
        let mut all = attributes(&output.html, " id=\"");
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        prop_assert_eq!(all.len(), count, "{}", output.html);
    }
}
