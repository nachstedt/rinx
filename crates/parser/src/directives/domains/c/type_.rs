use super::super::body::parse_object_body;
use super::dispatch::{CObjectOption, CObjectOptions};
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::DirectiveOptions;
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::section_levels::SectionLevels;
use rinx_ast::{CSignature, DomainObjectBody, NonEmptyVector};

/// Parses a `.. c:type::` body — same common flags and shape as
/// [`super::struct_::parse_c_struct`]/[`super::union::parse_c_union`]; real
/// Sphinx documents no options specific to `c:type` beyond the shared
/// object-description ones. Unlike `c:struct`/`c:union`, `c:type` has no
/// members of its own, but its body is still parsed as full block content
/// (rather than left opaque) so that nested definitions (e.g. enum-style
/// `.. c:macro::` constants) are indexed instead of silently dropped — see
/// `docs/dev/known_bugs.md`'s former `c:type` entry.
pub(crate) fn parse_c_type(
    signatures: NonEmptyVector<CSignature>,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> DomainObjectBody {
    let parsed =
        parse_object_body::<CObjectOptions>("c:type", invocation, section_levels, diagnostics);
    DomainObjectBody::CType {
        signatures,
        flags: parsed.flags,
        body: parsed.content,
    }
}

/// `.. c:type::`'s entry among the domain objects.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["type"],
    doc: "Describes a C type, a typedef among them.",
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
    use rinx_ast::{Directive, Node};

    /// The raw texts of parsed `c`-domain signatures, for asserting on what
    /// was written rather than on the name derived from it.
    fn signature_texts(signatures: &NonEmptyVector<CSignature>) -> Vec<&str> {
        signatures.as_slice().iter().map(CSignature::text).collect()
    }

    #[test]
    fn test_parse_creates_c_type_domain_object_bare_name() {
        // Given
        let input = ".. c:type:: PyMemAllocatorDomain\n\n   Enumeration of allocator domains.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::CType {
                            signatures,
                            flags,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signature_texts(signatures), ["PyMemAllocatorDomain"]);
            assert_eq!(flags, &rinx_ast::DescriptionFlags::default());
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected CType, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_creates_c_type_domain_object_typedef_alias_signature() {
        // Given — real Sphinx's `type name` typedef-alias form.
        let input = ".. c:type:: unsigned long ulong\n\n   An unsigned long alias.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::CType { signatures, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signature_texts(signatures), ["unsigned long ulong"]);
        } else {
            panic!("Expected CType, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_creates_c_type_domain_object_with_no_index_option() {
        // Given
        let input = ".. c:type:: Hidden\n   :no-index:\n\n   A hidden type.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::CType { flags, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(flags.has(rinx_ast::DescriptionFlag::NoIndex));
        } else {
            panic!("Expected CType, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_nested_c_macro_under_c_type_is_recursively_parsed() {
        // Given — the real CPython `c-api/memory.rst` shape (`docs/dev/known_bugs.md`):
        // a `.. c:type::` body nesting `.. c:macro::` constants, previously
        // swallowed as opaque `Directive::Unknown` text.
        let input = ".. c:type:: PyMemAllocatorDomain\n\n   .. c:macro:: PYMEM_DOMAIN_RAW\n\n      The raw domain.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::CType { body, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(body.len(), 1);
            assert!(matches!(
                &body[0],
                Node::Directive {
                    directive: Directive::DomainObject {
                        object: DomainObjectBody::CMacro { .. },
                        ..
                    },
                    ..
                }
            ));
        } else {
            panic!("Expected CType, got {:?}", doc.nodes[0]);
        }
    }
}
