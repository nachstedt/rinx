//! The two nodes a directive degrades to when it cannot become itself, and the
//! diagnostic each one reports.
//!
//! Both exist so that a construct this build cannot turn into content is still
//! *visible*: the renderer draws an error block quoting the source, rather than
//! dropping the directive and everything written inside it. The body is kept
//! with its relative indentation intact
//! ([`DirectiveInvocation::body_text`]), beside the source it was read from —
//! flattening every line's own leading whitespace, which
//! `body::join_body_lines` does for the callers that want data, would destroy
//! nested content's shape.
//!
//! Each builder pushes the diagnostic *and* returns the node, from the same
//! message, so the build log and the page cannot end up saying different
//! things about one directive.

use rinx_ast::{Diagnostic, DiagnosticCode, DiagnosticSubject, Directive, did_you_mean};

use crate::diagnostics::Diagnostics;

use super::invocation::DirectiveInvocation;

/// Degrades a directive whose name this build does not recognize.
///
/// The wording follows docutils' own (`unknown directive type "foo"`), since a
/// reader who knows Sphinx will recognize it. The diagnostic names the
/// directive as its subject too, so a front end can tell which extension it
/// belongs to without reading the message. It asks for the directives in
/// `meant`, those the name was probably meant for.
pub(in crate::directives) fn unknown_directive(
    invocation: &DirectiveInvocation<'_, '_>,
    meant: &[String],
    diagnostics: &mut Diagnostics,
) -> Directive {
    let name = invocation.name;
    diagnostics.push(
        Diagnostic::at(
            DiagnosticCode::DirectiveUnknown,
            format!(
                "unknown directive type '{name}'{}",
                did_you_mean(meant, "; ")
            ),
            invocation.span,
        )
        .about(DiagnosticSubject::Directive(name.to_lowercase())),
    );
    Directive::Unknown {
        name: name.to_string(),
        argument: invocation.argument_text(),
        body: invocation.body_text(),
        source: invocation.source.quoted(),
    }
}

/// Degrades a directive whose name this build recognizes but whose content it
/// cannot accept, reporting `code`/`message` as the reason, on the directive's
/// own line.
///
/// `message` is stored on the node as well as reported, because it is what the
/// rendered block prints: a page that said only "malformed directive" would
/// send its reader to the build log for the half that matters.
pub(in crate::directives) fn malformed_directive(
    invocation: &DirectiveInvocation<'_, '_>,
    code: DiagnosticCode,
    message: String,
    diagnostics: &mut Diagnostics,
) -> Directive {
    diagnostics.push(Diagnostic::at(code, message.clone(), invocation.span));
    malformed_node(invocation, message)
}

/// Builds the same degraded node *without* reporting, for a directive whose
/// reason was already reported by a shared checker that returns only
/// success/failure (`check_encoding`, `Clip::apply`) and so cannot hand its wording
/// back.
///
/// Prefer [`malformed_directive`] wherever the reason is in hand: it makes the
/// node's message and the diagnostic's the same string by construction. Where
/// this is used instead, `message` should say what the *outcome* was — the
/// reported diagnostic says why — rather than restating the checker's wording,
/// which would be a second copy free to drift.
pub(in crate::directives) fn malformed_node(
    invocation: &DirectiveInvocation<'_, '_>,
    message: String,
) -> Directive {
    Directive::Malformed {
        name: invocation.name.to_string(),
        argument: invocation.argument_text(),
        body: invocation.body_text(),
        source: invocation.source.quoted(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use crate::directives::rst_block::test_invocation;
    use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec, OptionSet};
    use rinx_ast::Domain;

    /// The invocation of a directive taking anything.
    fn invocation<'a>(
        name: &'a str,
        argument: &'a str,
        body: &'a [&'a str],
    ) -> DirectiveInvocation<'a, 'static> {
        let spec = DirectiveSpec {
            names: &[],
            doc: "A test directive.",
            arguments: Arguments::OPTIONAL_TEXT,
            content: ContentRule::Optional,
            content_hint: None,
            options: OptionSet::NONE,
            accepts_further: true,
        };
        test_invocation(
            name,
            &spec,
            argument,
            body,
            &mut Diagnostics::default(),
            &ParseCtx::with_domain(Domain::Py),
        )
    }

    #[test]
    fn test_unknown_directive_reports_the_name_and_keeps_the_source() {
        // Given
        let mut diagnostics = Diagnostics::default();
        let body = ["", "   graph TD;", "     A --> B;"];

        // When
        let directive = unknown_directive(
            &invocation("mermaid", "flow", &body),
            &["uml".to_string()],
            &mut diagnostics,
        );

        // Then
        let (found, _, _) = diagnostics.into_parts();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, DiagnosticCode::DirectiveUnknown);
        assert_eq!(
            found[0].message,
            "unknown directive type 'mermaid'; did you mean 'uml'?"
        );
        assert_eq!(
            found[0].subject,
            Some(DiagnosticSubject::Directive("mermaid".to_string()))
        );
        assert_eq!(
            directive,
            Directive::Unknown {
                name: "mermaid".to_string(),
                argument: "flow".to_string(),
                body: "\ngraph TD;\n  A --> B;".to_string(),
                source: ".. mermaid:: flow\n\n   graph TD;\n     A --> B;".to_string(),
            }
        );
    }

    #[test]
    fn test_malformed_directive_stores_the_message_it_reports() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let directive = malformed_directive(
            &invocation("figure", "", &["", "   A caption."]),
            DiagnosticCode::DirectiveMissingArgument,
            "figure: the directive needs an image path".to_string(),
            &mut diagnostics,
        );

        // Then
        let (found, _, _) = diagnostics.into_parts();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, DiagnosticCode::DirectiveMissingArgument);
        assert_eq!(found[0].span.map(|span| span.start.line), Some(1));
        let Directive::Malformed {
            name,
            argument,
            body,
            message,
            ..
        } = directive
        else {
            panic!("expected a malformed directive");
        };
        assert_eq!((name.as_str(), argument.as_str()), ("figure", ""));
        assert_eq!(body, "\nA caption.");
        assert_eq!(message, found[0].message);
    }

    #[test]
    fn test_malformed_node_keeps_relative_indentation_of_its_body() {
        // Given
        let body = ["   :file: missing.csv", "", "      indented"];

        // When
        let directive = malformed_node(
            &invocation("csv-table", "Fruits", &body),
            "csv-table: cannot read the data".to_string(),
        );

        // Then
        let Directive::Malformed { body, .. } = directive else {
            panic!("expected a malformed directive");
        };
        assert_eq!(body, ":file: missing.csv\n\n   indented");
    }

    #[test]
    fn test_an_error_node_quotes_the_directive_as_written_wherever_it_stands() {
        // Given — a name in capitals, odd spacing and four blanks' indentation
        let written = ".. Mermaid ::   flow\n\n\n    A\n      B";
        let nested = format!("Moved.\n\n- {}\n", written.replace('\n', "\n  "));

        // When / Then
        for input in [written, nested.as_str()] {
            let document = crate::parse_document("test.rst", input);
            let mut sources = Vec::new();
            rinx_ast::walk_nodes(&document.nodes, &mut |node| {
                if let rinx_ast::Node::Directive {
                    directive: Directive::Unknown { source, .. },
                    ..
                } = node
                {
                    sources.push(source.clone());
                }
            });
            assert_eq!(sources, [written], "{input}");
        }
    }
}
