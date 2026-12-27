use super::super::body::{DescriptionOption, ObjectOptions, parse_object_body};
use super::dispatch::PyObjectOption;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::{DirectiveOptions, directive_options};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::section_levels::SectionLevels;
use rinx_ast::{DescriptionFlags, DomainObjectBody, NonEmptyVector};

/// Parses a `.. py:attribute::` body: its option block, then its content.
pub(crate) fn parse_py_attribute(
    signatures: NonEmptyVector<String>,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> DomainObjectBody {
    let parsed = parse_object_body::<AttributeOptions>(
        "py:attribute",
        invocation,
        section_levels,
        diagnostics,
    );
    let options = parsed.options;
    DomainObjectBody::PyAttribute {
        flags: parsed.flags,
        module: options.module,
        signatures,
        type_: options.type_,
        value: options.value,
        canonical: options.canonical,
        body: parsed.content,
    }
}

/// The options `.. py:attribute::` takes beyond the object-description
/// flags: `:type:`, `:value:`, `:canonical:`, and the `:module:` every `py`
/// object takes.
#[derive(Debug, Default, PartialEq, Eq)]
struct AttributeOptions {
    type_: Option<String>,
    value: Option<String>,
    canonical: Option<String>,
    module: Option<String>,
}

directive_options! {
    /// The options `.. py:attribute::` takes: Sphinx's `PyAttribute`'s.
    enum AttributeOption {
        /// `:type:`.
        Type(String) => (["type"], "The attribute's type."),
        /// `:value:`.
        Value(String) => (["value"], "The attribute's value, as it is shown."),
        /// `:canonical:`.
        Canonical(String) => (["canonical"], "The attribute's name where it is defined, if documented elsewhere.");
        Py(PyObjectOption),
        Description(DescriptionOption),
    }
}

impl ObjectOptions for AttributeOptions {
    type Option = AttributeOption;

    fn read(&mut self, option: AttributeOption, flags: &mut DescriptionFlags) {
        match option {
            AttributeOption::Type(value) => self.type_ = Some(value),
            AttributeOption::Value(value) => self.value = Some(value),
            AttributeOption::Canonical(value) => self.canonical = Some(value),
            AttributeOption::Py(PyObjectOption::Module(module)) => self.module = Some(module),
            AttributeOption::Description(option) => flags.set(option.flag()),
        }
    }
}

/// `.. py:attribute::`'s entry among the domain objects.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["attribute"],
    doc: "Describes an attribute of a Python class.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <AttributeOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

#[cfg(test)]
mod tests {
    use super::super::super::body::test_support::read_options;
    use super::*;
    use crate::parse_document;
    use rinx_ast::{Directive, Node};

    #[test]
    fn test_attribute_options_read_every_option_in_any_order() {
        // Given
        let body = [
            ":canonical: mymodule.MyClass.name",
            ":module: mymodule.other",
            ":value: \"anonymous\"",
            ":type: str",
            "",
            "The greeter's name.",
        ];

        // When
        let (options, _, unrecognized) = read_options::<AttributeOptions>(&body);

        // Then
        assert_eq!(
            options,
            AttributeOptions {
                type_: Some("str".to_string()),
                value: Some("\"anonymous\"".to_string()),
                canonical: Some("mymodule.MyClass.name".to_string()),
                module: Some("mymodule.other".to_string()),
            }
        );
        assert!(unrecognized.is_empty());
    }
    #[test]
    fn test_attribute_options_read_nothing_from_a_plain_body() {
        // Given
        let body = ["The greeter's name."];

        // When
        let (options, _, unrecognized) = read_options::<AttributeOptions>(&body);

        // Then
        assert_eq!(options, AttributeOptions::default());
        assert!(unrecognized.is_empty());
    }
    #[test]
    fn test_parse_creates_py_attribute_domain_object() {
        // Given
        let input = ".. py:attribute:: Greeter.name\n\n   The greeter's name.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyAttribute {
                            flags: _,
                            signatures,
                            type_,
                            value,
                            canonical,
                            module: _,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signatures.as_slice(), ["Greeter.name"]);
            assert_eq!(type_, &None);
            assert_eq!(value, &None);
            assert_eq!(canonical, &None);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected PyAttribute, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_py_attribute_with_type_value_and_canonical_options() {
        // Given
        let input = ".. py:attribute:: Greeter.name\n   :type: str\n   :value: \"anonymous\"\n   :canonical: mymodule.MyClass.name\n\n   The greeter's name.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyAttribute {
                            type_,
                            value,
                            canonical,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(type_.as_deref(), Some("str"));
            assert_eq!(value.as_deref(), Some("\"anonymous\""));
            assert_eq!(canonical.as_deref(), Some("mymodule.MyClass.name"));
            assert_eq!(body.len(), 1);
            assert!(matches!(body[0], Node::Paragraph { .. }));
        } else {
            panic!("Expected PyAttribute, got {:?}", doc.nodes[0]);
        }
    }
}
