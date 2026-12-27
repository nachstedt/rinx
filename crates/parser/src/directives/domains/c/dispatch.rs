//! The `c`-domain object-type dispatch and up-front signature parsing.

use crate::diagnostics::Diagnostics;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use rinx_ast::{
    CSignature, DescriptionFlags, Diagnostic, DiagnosticCode, DomainObjectBody, NameSource,
    NonEmptyVector, Span,
};

use crate::section_levels::SectionLevels;

use super::super::body::{DescriptionOption, ObjectOptions, parse_object_body};
use super::super::object_type::DirectiveObjectType;
use super::member::parse_c_member;
use super::struct_::parse_c_struct;
use super::type_::parse_c_type;
use super::union::parse_c_union;
use crate::directives::options::{DirectiveOptions, directive_options};

directive_options! {
    /// The options every `c` object type takes: Sphinx's `CObject`'s.
    pub(super) enum CObjectOption {
        _ => (["single-line-parameter-list"], Flag, "Writes the parameters on one line, however long.");
        Description(DescriptionOption),
    }
}

/// The options of a `c` object, which reads none of its own.
#[derive(Default)]
pub(super) struct CObjectOptions;

impl ObjectOptions for CObjectOptions {
    type Option = CObjectOption;

    fn read(&mut self, option: CObjectOption, flags: &mut DescriptionFlags) {
        match option {
            CObjectOption::Description(option) => flags.set(option.flag()),
        }
    }
}

/// Dispatches the six `c`-domain object types to their respective parsers.
/// Only ever called with a `DirectiveObjectType::C*` variant (enforced by
/// [`super::super::object::parse_domain_object`]'s own match arm), so the non-`c`
/// variants are unreachable here.
pub(crate) fn parse_c_domain_object(
    object_type: DirectiveObjectType,
    signatures: &NonEmptyVector<String>,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    signature_span: Option<Span>,
) -> DomainObjectBody {
    let signatures = parse_c_signatures(signatures, diagnostics, signature_span);
    match object_type {
        DirectiveObjectType::CFunction => {
            let parsed = parse_object_body::<CObjectOptions>(
                "c:function",
                invocation,
                section_levels,
                diagnostics,
            );
            DomainObjectBody::CFunction {
                signatures,
                flags: parsed.flags,
                body: parsed.content,
            }
        }
        DirectiveObjectType::CMacro => {
            let parsed = parse_object_body::<CObjectOptions>(
                "c:macro",
                invocation,
                section_levels,
                diagnostics,
            );
            DomainObjectBody::CMacro {
                signatures,
                flags: parsed.flags,
                body: parsed.content,
            }
        }
        DirectiveObjectType::CStruct => {
            parse_c_struct(signatures, invocation, section_levels, diagnostics)
        }
        DirectiveObjectType::CUnion => {
            parse_c_union(signatures, invocation, section_levels, diagnostics)
        }
        DirectiveObjectType::CMember => {
            parse_c_member(signatures, invocation, section_levels, diagnostics)
        }
        DirectiveObjectType::CType => {
            parse_c_type(signatures, invocation, section_levels, diagnostics)
        }
        DirectiveObjectType::PyFunction
        | DirectiveObjectType::PyDecorator
        | DirectiveObjectType::PyModule
        | DirectiveObjectType::PyData
        | DirectiveObjectType::PyMethod
        | DirectiveObjectType::PyClassmethod
        | DirectiveObjectType::PyStaticmethod
        | DirectiveObjectType::PyDecoratorMethod
        | DirectiveObjectType::PyClass
        | DirectiveObjectType::PyAttribute
        | DirectiveObjectType::PyException
        | DirectiveObjectType::StdCmdoption => {
            unreachable!("parse_c_domain_object called with a non-c object type")
        }
    }
}

/// Derives each signature's declared name up front, so it is computed once
/// here at parse time rather than re-derived in every later phase.
///
/// Signatures whose declaration grammar isn't covered still yield a name (via
/// [`CSignature`]'s heuristic fallback) so no cross-reference target is lost;
/// each one emits a diagnostic instead, which is what makes the remaining
/// grammar gaps countable against a real corpus.
fn parse_c_signatures(
    signatures: &NonEmptyVector<String>,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> NonEmptyVector<CSignature> {
    let parsed = signatures.map(|text| CSignature::parse(text.clone()));
    for signature in parsed.as_slice() {
        if signature.name_source() == NameSource::Fallback {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::CDeclUnparsed,
                format!(
                    "c signature: could not parse declaration '{}'; fell back to the name heuristic, which read '{}'",
                    signature.text(),
                    signature.name()
                ),
                span,
            ));
        }
    }
    parsed
}

/// `.. c:function::`'s entry among the domain objects.
pub(in crate::directives) const FUNCTION_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["function"],
    doc: "Describes a C function.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <CObjectOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// `.. c:macro::`'s entry among the domain objects.
pub(in crate::directives) const MACRO_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["macro"],
    doc: "Describes a C preprocessor macro.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <CObjectOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::Domain;
    use rinx_ast::{Directive, Node};

    /// The raw texts of parsed `c`-domain signatures, for asserting on what
    /// was written rather than on the name derived from it.
    fn signature_texts(signatures: &NonEmptyVector<CSignature>) -> Vec<&str> {
        signatures.as_slice().iter().map(CSignature::text).collect()
    }

    #[test]
    fn test_parse_c_function_reads_the_object_description_flags() {
        // Given — `c-api/` writes these on functions documented twice.
        let input = ".. c:function:: int add(int a, int b)\n   :no-index-entry:\n   :no-contents-entry:\n\n   Adds.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let Some(Node::Directive {
            directive: Directive::DomainObject { object, .. },
            ..
        }) = doc.nodes.first()
        else {
            panic!("Expected a domain object, got {:?}", doc.nodes);
        };
        assert!(object.no_index_entry());
        assert!(object.no_contents_entry());
        assert!(!object.no_index());
        assert_eq!(object.body().len(), 1);
    }
    #[test]
    fn test_parse_c_macro_reads_no_index() {
        // Given
        let input = ".. c:macro:: PY_SSIZE_T_MAX\n   :noindex:\n\n   The maximum.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let Some(Node::Directive {
            directive: Directive::DomainObject { object, .. },
            ..
        }) = doc.nodes.first()
        else {
            panic!("Expected a domain object, got {:?}", doc.nodes);
        };
        assert!(object.no_index());
    }
    #[test]
    fn test_parse_creates_c_function_domain_object() {
        // Given
        let input = ".. c:function:: int add(int a, int b)\n\n   Adds two numbers.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::CFunction { signatures, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signature_texts(signatures), ["int add(int a, int b)"]);
        } else {
            panic!("Expected CFunction, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_creates_c_macro_domain_object_bare_name() {
        // Given — an object-like macro, with no parens
        let input = ".. c:macro:: PY_SSIZE_T_MAX\n\n   The maximum value of a Py_ssize_t.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::CMacro {
                            flags: _,
                            signatures,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signature_texts(signatures), ["PY_SSIZE_T_MAX"]);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected CMacro, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_creates_c_macro_domain_object_function_like() {
        // Given — a function-like macro, with no return type or param types
        let input = ".. c:macro:: MAX(a, b)\n\n   Expands to whichever of a or b is greater.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::CMacro { signatures, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signature_texts(signatures), ["MAX(a, b)"]);
        } else {
            panic!("Expected CMacro, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_bare_macro_directive_resolves_via_default_domain() {
        // Given
        let input = ".. macro:: MAX(a, b)\n\n   Expands to whichever of a or b is greater.";

        // When
        let doc =
            crate::parse("test.rst", input, &crate::ParseCtx::with_domain(Domain::C)).document;

        // Then
        assert_eq!(doc.nodes.len(), 1);
        assert!(matches!(
            &doc.nodes[0],
            Node::Directive {
                directive: Directive::DomainObject {
                    object: DomainObjectBody::CMacro { .. },
                    ..
                },
                ..
            }
        ));
    }
    #[test]
    fn test_parse_bare_function_directive_resolves_via_default_domain() {
        // Given
        let input = ".. function:: greet(name)\n\n   Greets the given name.";

        // When
        let doc =
            crate::parse("test.rst", input, &crate::ParseCtx::with_domain(Domain::C)).document;

        // Then
        assert_eq!(doc.nodes.len(), 1);
        assert!(matches!(
            &doc.nodes[0],
            Node::Directive {
                directive: Directive::DomainObject {
                    object: DomainObjectBody::CFunction { .. },
                    ..
                },
                ..
            }
        ));
    }
    #[test]
    fn test_parse_derives_the_name_of_a_function_pointer_typedef() {
        // Given — `Doc/c-api/init.rst`'s real declaration.
        let input =
            ".. c:type:: int (*Py_tracefunc)(PyObject *obj, int what)\n\n   A tracing function.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — the name comes from the declarator, not the return type.
        let Node::Directive {
            directive: Directive::DomainObject { object, .. },
            ..
        } = &doc.nodes[0]
        else {
            panic!("Expected a domain object, got {:?}", doc.nodes[0]);
        };
        assert_eq!(object.names().as_slice(), ["Py_tracefunc"]);
    }
    #[test]
    fn test_parse_emits_no_diagnostic_for_a_well_formed_c_signature() {
        // Given
        let input = ".. c:type:: int (*Py_tracefunc)(PyObject *obj)\n\n   A tracing function.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(
            !doc.diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.starts_with("c signature:")),
            "unexpected signature diagnostics: {:?}",
            doc.diagnostics
        );
    }
    #[test]
    fn test_parse_emits_a_diagnostic_for_an_unparseable_c_signature() {
        // Given — prose where a declaration belongs, which still has to
        // produce *some* target rather than being dropped.
        let input = ".. c:type:: >>> not a declaration <<<\n\n   Body.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — one diagnostic, naming the offending signature.
        let signature_diagnostics: Vec<&Diagnostic> = doc
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.starts_with("c signature:"))
            .collect();
        assert_eq!(signature_diagnostics.len(), 1);
        assert!(
            signature_diagnostics[0]
                .message
                .contains(">>> not a declaration <<<"),
            "diagnostic should quote the signature: {}",
            signature_diagnostics[0].message
        );
    }
    #[test]
    fn test_parse_reports_a_closing_bracket_nothing_opened() {
        // Given
        let signatures = [
            "c:member:: int a = x ]",
            "c:var:: int a : 3 ]",
            "c:function:: int f(int a) = x ]",
            "c:function:: int f(int a = x ])",
            "c:type:: int a[]]",
            "c:macro:: MAX(a, b)]",
        ];

        for signature in signatures {
            // When
            let doc = parse_document("test.rst", &format!(".. {signature}\n\n   Body."));

            // Then
            let codes: Vec<DiagnosticCode> = doc
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code)
                .collect();
            assert_eq!(codes, [DiagnosticCode::CDeclUnparsed], "{signature}");
        }
    }
    #[test]
    fn test_parse_reads_a_bracket_inside_a_character_literal() {
        // Given
        let input = ".. c:member:: char close = ']'\n\n   Body.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let Some(Node::Directive {
            directive: Directive::DomainObject { object, .. },
            ..
        }) = doc.nodes.first()
        else {
            panic!("Expected a domain object, got {:?}", doc.nodes);
        };
        assert_eq!(object.names().as_slice(), ["close"]);
    }
    #[test]
    fn test_parse_reports_only_the_unparseable_signature_of_a_multi_signature_object() {
        // Given — one directive declaring two aliases, only one of which is
        // malformed; each signature is parsed independently.
        let input = ".. c:type:: int (*Py_tracefunc)(PyObject *obj)\n            >>> nonsense <<<\n\n   Body.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let signature_diagnostics: Vec<&Diagnostic> = doc
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.starts_with("c signature:"))
            .collect();
        assert_eq!(signature_diagnostics.len(), 1);
        assert!(
            signature_diagnostics[0]
                .message
                .contains(">>> nonsense <<<")
        );
    }
    #[test]
    fn test_parse_c_signatures_records_the_name_source_per_signature() {
        // Given — a parseable declaration followed by an unparseable one.
        let signatures = NonEmptyVector::new(
            "int (*Py_tracefunc)(PyObject *obj)".to_string(),
            vec![">>> nonsense <<<".to_string()],
        );
        let mut diagnostics = Diagnostics::default();

        // When
        let parsed = parse_c_signatures(&signatures, &mut diagnostics, None);

        // Then
        assert_eq!(parsed.as_slice()[0].name_source(), NameSource::Parsed);
        assert_eq!(parsed.as_slice()[0].name(), "Py_tracefunc");
        assert_eq!(parsed.as_slice()[1].name_source(), NameSource::Fallback);
        assert_eq!(diagnostics.len(), 1);
    }
    #[test]
    fn test_parse_c_signatures_emits_no_diagnostics_when_all_signatures_parse() {
        // Given
        let signatures = NonEmptyVector::new(
            "unsigned long ulong".to_string(),
            vec!["PyObject *(*unaryfunc)(PyObject *)".to_string()],
        );
        let mut diagnostics = Diagnostics::default();

        // When
        let parsed = parse_c_signatures(&signatures, &mut diagnostics, None);

        // Then
        assert!(diagnostics.is_empty());
        assert_eq!(parsed.as_slice()[0].name(), "ulong");
        assert_eq!(parsed.as_slice()[1].name(), "unaryfunc");
    }
}
