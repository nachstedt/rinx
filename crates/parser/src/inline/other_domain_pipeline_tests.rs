//! Roles written bare whose domain is not the document's default one, which
//! Sphinx looks up in the default domain, in `std` and among docutils' roles
//! only.

use rinx_ast::{DiagnosticCode, Domain, InlineNode, ObjectType};

use super::role_table::ROLES;
use crate::{IgnoredRoles, ParseCtx, ParserConfig};

/// The first paragraph's inline nodes and the reports of `input`, in a
/// document whose default domain is `domain`.
fn read(input: &str, ctx: &ParseCtx<'_>) -> (Vec<InlineNode>, Vec<(DiagnosticCode, String)>) {
    let document = crate::parse("test.rst", input, ctx).document;
    let content = document.nodes.iter().find_map(|node| match node {
        rinx_ast::Node::Paragraph { content, .. } => Some(content.clone()),
        _ => None,
    });
    let reports = document
        .diagnostics
        .into_iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message))
        .collect();
    (content.expect("a paragraph"), reports)
}

fn unknown(message: &str) -> Vec<(DiagnosticCode, String)> {
    vec![(DiagnosticCode::InterpretedUnknownRole, message.to_string())]
}

#[test]
fn test_a_bare_role_of_another_domain_is_reported_with_its_qualified_spelling() {
    // Given
    for (written, domain, name, qualified) in [
        (":macro:`x`", Domain::Py, "macro", "c:macro"),
        (":Struct:`x`", Domain::Py, "Struct", "c:struct"),
        ("`x`:union:", Domain::Py, "union", "c:union"),
        (":var:`x`", Domain::Py, "var", "c:var"),
        (":enum:`x`", Domain::Py, "enum", "c:enum"),
        (":class:`x`", Domain::C, "class", "py:class"),
        (":const:`x`", Domain::C, "const", "py:const"),
        ("`x`:meth:", Domain::C, "meth", "py:meth"),
        (":obj:`x`", Domain::C, "obj", "py:obj"),
        (
            ":external:macro:`x`",
            Domain::Py,
            "external:macro",
            "external:c:macro",
        ),
        (
            ":external+a*b:macro:`x`",
            Domain::Py,
            "external+a*b:macro",
            "external+a*b:c:macro",
        ),
    ] {
        // When
        let (content, reports) = read(written, &ParseCtx::with_domain(domain));

        // Then — reported, and shown as written
        assert_eq!(
            reports,
            unknown(&format!(
                "unknown interpreted text role '{name}'; did you mean '{qualified}'?"
            )),
            "{written}"
        );
        assert_eq!(content, [InlineNode::Text(written.to_string())]);
    }
}

#[test]
fn test_every_bare_role_its_default_domain_lacks_is_reported() {
    for domain in [Domain::Py, Domain::C] {
        let lacks = |name: &str| {
            !ROLES
                .iter()
                .any(|role| role.spec.names.contains(&name) && role.spec.accepts_bare_name(domain))
        };
        for name in ROLES
            .iter()
            .flat_map(|role| role.spec.names)
            .filter(|name| lacks(name))
        {
            // When
            let (_, reports) = read(&format!(":{name}:`x`"), &ParseCtx::with_domain(domain));

            // Then
            assert_eq!(reports.len(), 1, "{name} in {domain}: {reports:?}");
        }
    }
}

#[test]
fn test_a_bare_role_both_domains_have_is_reported_as_the_default_domains() {
    // Given / When — `py` has a `:type:` this build does not implement
    let (_, reports) = read(":type:`x`", &ParseCtx::with_domain(Domain::Py));

    // Then
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0, DiagnosticCode::InterpretedUnsupportedRole);
}

#[test]
fn test_a_role_defined_under_another_domains_role_name_is_the_documents() {
    // Given
    let input = ".. role:: macro(code)\n\n:macro:`x`\n";

    // When
    let (in_py, py_reports) = read(input, &ParseCtx::with_domain(Domain::Py));
    let (in_c, c_reports) = read(input, &ParseCtx::with_domain(Domain::C));

    // Then — the default domain's role comes first, and only that
    assert_eq!(py_reports, []);
    assert!(matches!(in_py[..], [InlineNode::Code { .. }]), "{in_py:?}");
    assert_eq!(c_reports[0].0, DiagnosticCode::RoleBuiltinName);
    assert!(
        matches!(
            in_c[..],
            [InlineNode::DomainObjectReference {
                object_type: ObjectType::C(_),
                ..
            }]
        ),
        "{in_c:?}"
    );
}

#[test]
fn test_a_default_role_of_another_domain_is_refused_with_its_qualified_spelling() {
    // Given / When
    let (content, reports) = read(
        ".. default-role:: macro\n\n`x`\n",
        &ParseCtx::with_domain(Domain::Py),
    );

    // Then
    assert_eq!(
        reports,
        [(
            DiagnosticCode::DefaultRoleUnknownRole,
            "default-role: ':macro:' is not a role this build knows; did you mean 'c:macro'?"
                .to_string()
        )]
    );
    assert_eq!(content, [InlineNode::TitleReference("x".to_string())]);
}

#[test]
fn test_an_ignored_role_of_another_domain_shows_its_text() {
    // Given
    let config = ParserConfig {
        ignored_roles: IgnoredRoles::new(vec!["macro".to_string()]).expect("`c` alone has it"),
        ..ParserConfig::default()
    };
    let ctx = ParseCtx::with_domain(Domain::Py).with_parser_config(&config);

    // When
    let (content, reports) = read(":macro:`x`", &ctx);

    // Then
    assert_eq!(content, [InlineNode::Text("x".to_string())]);
    assert_eq!(reports, []);
}
