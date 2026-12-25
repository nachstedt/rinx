//! Twins made from the spec of each role.

use rinx_ast::Domain;
use rinx_entity::EntitySchema;
use rinx_parser::ExternalPrefix;

use crate::compare::difference;
use crate::support::{for_each_role, schema};

/// What a role is applied to: a target with and without a title, what some
/// role reads in a way of its own, and what another refuses.
const TEXTS: &[&str] = &[
    "a",
    "!a",
    "~a.b",
    ".a.b()",
    "a b <c>",
    "!a <b>",
    "a <b> c",
    "<a>",
    "a *b* -- \"c\"",
    "8",
    "8#a",
    "8 <a>",
    "a <8>",
    "99999",
    "%s <a>",
    "a {name} <b>",
    "a {nope} <b>",
    "single: a; b",
    "a <pair: b>",
    "--a b",
    "/a.txt",
    "a.txt",
    "https://example.org/a",
    "2024-3094",
    "CVE-2024-3094",
];

/// A page around a role, in both formats, which stands at the `@`.
const PLACES: &[(&str, &str)] = &[
    ("Before @ after.\n", "Before @ after.\n"),
    (
        "Title @\n=======================================================================\n",
        "# Title @\n",
    ),
    ("* a\n\n  * @\n", "* a\n\n  * @\n"),
    (".. note:: a @\n", "~~~{note} a @\n~~~\n"),
    (
        ".. code-block:: py\n   :caption: a @\n\n   b\n",
        "```{code-block} py\n:caption: a @\nb\n```\n",
    ),
    (
        ".. list-table::\n\n   * - a\n     - @\n",
        "```{list-table}\n* - a\n  - @\n```\n",
    ),
];

/// The names the role called `name` of `domains` is written with anywhere.
fn spellings(name: &str, domains: &[Domain], external: ExternalPrefix) -> Vec<String> {
    let mut spellings = vec![name.to_string(), name.to_uppercase()];
    spellings.extend(
        domains
            .iter()
            .map(|domain| format!("{}:{name}", domain.as_str())),
    );
    if external != ExternalPrefix::Unread {
        spellings.push(format!("external:{name}"));
        spellings.push(format!("external+inv:{name}"));
    }
    spellings
}

/// The first difference between the twins of the role written as `name`.
fn first_difference(name: &str, schema: &EntitySchema) -> Option<String> {
    let twins = |text: &str, (rst, myst): (&str, &str)| {
        difference(
            &rst.replace('@', &format!(":{name}:`{text}`")),
            &myst.replace('@', &format!("{{{name}}}`{text}`")),
            schema,
        )
    };
    let in_text = |text: &&str| twins(text, PLACES[0]);
    TEXTS
        .iter()
        .find_map(in_text)
        .or_else(|| PLACES.iter().find_map(|&place| twins("a b <c>", place)))
}

#[test]
fn test_every_role_reads_the_same_in_both_formats() {
    // Given
    let schema = schema();

    // When
    let mut differences = Vec::new();
    for_each_role(&schema, |names, domains, external| {
        for name in names {
            for spelling in spellings(name, domains, external) {
                differences.extend(first_difference(&spelling, &schema));
            }
        }
    });

    // Then
    let count = differences.len();
    assert!(
        differences.is_empty(),
        "{count} differ:\n{}",
        differences.join("\n\n")
    );
}

#[test]
fn test_a_role_nothing_knows_reads_the_same_in_both_formats() {
    // Given
    let schema = schema();

    for name in ["nope", "kbd", "c:nope", "no-such+a", "c:macro", "macro"] {
        // When / Then
        assert_eq!(first_difference(name, &schema), None);
    }
}
