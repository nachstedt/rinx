//! The letter case of a directive's, a role's and an option's name, through
//! the whole parse: ignored, as docutils and Sphinx lower each before looking
//! it up, except where a schema declares names holding capitals.

use rinx_ast::{DiagnosticCode, Directive, Document, Domain, Node};
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};

use crate::ParseCtx;

/// `source` parsed under the `py` default domain and `schema`.
fn parse(source: &str, schema: &EntitySchema) -> Document {
    let ctx = ParseCtx::with_domain(Domain::Py).with_schema(schema);
    crate::parse("test.rst", source, &ctx).document
}

/// Asserts that `written` is read as `lowered`, without a word about it.
fn assert_read_alike(written: &str, lowered: &str, schema: &EntitySchema) {
    let written_document = parse(written, schema);
    let lowered_document = parse(lowered, schema);
    assert_eq!(written_document.diagnostics, [], "{written}");
    assert_eq!(written_document.nodes, lowered_document.nodes, "{written}");
}

/// A schema of names with and without capitals.
fn schema() -> EntitySchema {
    load_schema(
        r#"
[[entity_type]]
name = "req"
[[entity_type.attribute]]
name = "Status"
type = "string"
[[entity_type.section]]
name = "how-to"

[[entity_type]]
name = "Spec"

[[entity_type]]
name = "Test"

[[entity_type]]
name = "TEST"

[[entity_type]]
name = "Note"

[[role]]
name = "need"

[[role]]
name = "Term"
"#,
        &NoReservedNames,
    )
    .expect("the schema loads")
}

#[test]
fn test_a_directive_is_read_in_any_letter_case() {
    // Given
    let empty = EntitySchema::empty_ref();
    for (written, lowered) in [
        (".. Note:: Text", ".. note:: Text"),
        (".. TIP::\n\n   Text", ".. tip::\n\n   Text"),
        (".. Contents::", ".. contents::"),
        (".. Code-Block:: c\n\n   x;", ".. code-block:: c\n\n   x;"),
        (".. VersionAdded:: 1.0", ".. versionadded:: 1.0"),
        // Of a domain, and one that sets a scope.
        (".. Function:: f()", ".. function:: f()"),
        (".. C:Function:: int f()", ".. c:function:: int f()"),
        (".. Std:Option:: -v", ".. std:option:: -v"),
        (".. PY:CurrentModule:: m", ".. py:currentmodule:: m"),
        // One a substitution definition embeds.
        (".. |a| Replace:: b\n\n|a|", ".. |a| replace:: b\n\n|a|"),
        (".. |a| IMAGE:: b.png\n\n|a|", ".. |a| image:: b.png\n\n|a|"),
    ] {
        // When / Then
        assert_read_alike(written, lowered, empty);
    }
}

#[test]
fn test_an_option_is_read_in_any_letter_case() {
    // Given
    let empty = EntitySchema::empty_ref();
    for (written, lowered) in [
        (
            ".. image:: a.png\n   :Alt: A\n   :ALIGN: Left",
            ".. image:: a.png\n   :alt: A\n   :align: left",
        ),
        (
            ".. py:function:: f()\n   :NoIndex:",
            ".. py:function:: f()\n   :noindex:",
        ),
        (
            ".. note::\n   :Collapsible: Open\n\n   Text",
            ".. note::\n   :collapsible: open\n\n   Text",
        ),
        (
            ".. contents::\n   :Backlinks: Top",
            ".. contents::\n   :backlinks: top",
        ),
    ] {
        // When / Then
        assert_read_alike(written, lowered, empty);
    }
}

#[test]
fn test_an_option_given_again_in_another_case_is_a_duplicate() {
    // Given / When
    let document = parse(
        ".. image:: a.png\n   :alt: A\n   :Alt: B\n",
        EntitySchema::empty_ref(),
    );

    // Then
    let codes: Vec<DiagnosticCode> = document.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [DiagnosticCode::DirectiveDuplicateOption]);
}

#[test]
fn test_a_role_is_read_in_any_letter_case() {
    // Given
    let empty = EntitySchema::empty_ref();
    for (written, lowered) in [
        ("See :PEP:`8`.", "See :pep:`8`."),
        ("H\\ :Sub:`2`\\ O", "H\\ :sub:`2`\\ O"),
        ("See :Ref:`a <b>`.", "See :ref:`a <b>`."),
        ("See :Py:Func:`f`.", "See :py:func:`f`."),
        ("See :C:DATA:`d`.", "See :c:data:`d`."),
        ("See :external:Doc:`d`.", "See :external:doc:`d`."),
        ("See `8`:Pep:.", "See `8`:pep:."),
        (
            ".. default-role:: Any\n\nSee `x`.",
            ".. default-role:: any\n\nSee `x`.",
        ),
    ] {
        // When / Then
        assert_read_alike(written, lowered, empty);
    }
}

#[test]
fn test_a_name_a_schema_declares_is_read_in_any_letter_case() {
    // Given
    let schema = schema();
    for (written, declared) in [
        (
            ".. Req::\n   :ID: R1\n   :status: open\n\n   .. How-To::\n\n      Text",
            ".. req::\n   :id: R1\n   :Status: open\n\n   .. how-to::\n\n      Text",
        ),
        (".. spec::\n   :id: S1", ".. Spec::\n   :id: S1"),
        ("See :Need:`R1`.", "See :need:`R1`."),
        (
            ".. entity-update:: R1\n   :status: open",
            ".. entity-update:: R1\n   :Status: open",
        ),
    ] {
        // When / Then
        assert_read_alike(written, declared, &schema);
    }
}

#[test]
fn test_a_name_a_schema_declares_with_capitals_means_itself() {
    // Given
    let schema = schema();

    // When
    let entity = parse(".. Note::\n   :id: N1", &schema);
    let admonition = parse(".. NOTE:: A", &schema);
    let entity_role = parse("See :Term:`N1`.", &schema);
    let term = parse("See :TERM:`N1`.", &schema);

    // Then
    let directive = |document: &Document| match &document.nodes[..] {
        [Node::Directive { directive, .. }] => directive.clone(),
        other => panic!("one directive, got {other:?}"),
    };
    assert!(matches!(directive(&entity), Directive::Entity(_)));
    assert!(matches!(
        directive(&admonition),
        Directive::Admonition { .. }
    ));
    assert!(format!("{:?}", entity_role.nodes).contains("EntityReference"));
    assert!(format!("{:?}", term.nodes).contains("TermReference"));
}

#[test]
fn test_a_name_two_declared_ones_differ_from_in_case_is_reported_with_both() {
    // Given / When
    let document = parse(".. test:: A", &schema());

    // Then
    let messages: Vec<&str> = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["unknown directive type 'test'; did you mean 'TEST' or 'Test'?"]
    );
}

#[test]
fn test_a_mistyped_name_in_another_case_is_still_reported() {
    // Given / When
    let document = parse(".. Code Block:: python", EntitySchema::empty_ref());

    // Then
    assert_eq!(
        document.diagnostics[0].message,
        "unknown directive type 'Code Block'; did you mean 'code-block'?"
    );
}
