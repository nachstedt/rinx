use super::super::body::{DescriptionOption, ObjectOptions, parse_object_body};
use super::dispatch::PyObjectOption;
use crate::diagnostics::Diagnostics;
use crate::directives::domains::object_type::DirectiveObjectType;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::{DirectiveOptions, directive_options};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::section_levels::SectionLevels;
use rinx_ast::{DescriptionFlags, DomainObjectBody, NonEmptyVector};
use std::collections::BTreeSet;

/// The `py:method`-alias directive-name flags that [`parse_py_method`]
/// forces on regardless of the body's own option lines — one field per
/// legacy alias (`.. classmethod::`, `.. staticmethod::`,
/// `.. decoratormethod::`), bundled into one type purely so the function
/// accepting them stays under clippy's argument-count lint; a plain
/// `.. py:method::` passes [`Self::NONE`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ForcedMethodFlags {
    classmethod: bool,
    staticmethod: bool,
    decorator: bool,
}

impl ForcedMethodFlags {
    const NONE: Self = Self {
        classmethod: false,
        staticmethod: false,
        decorator: false,
    };

    /// Derives the flags a `py:method`-family [`DirectiveObjectType`] forces
    /// on. Only ever called with one of the four variants this covers
    /// (enforced by [`parse_py_domain_object`]'s own match arm), so any other
    /// variant is unreachable here — kept as a `const fn` on this type,
    /// rather than inlined per call site, purely to keep
    /// `parse_py_domain_object` under clippy's line-count lint.
    pub(crate) fn for_directive(object_type: DirectiveObjectType) -> Self {
        match object_type {
            DirectiveObjectType::PyMethod => Self::NONE,
            DirectiveObjectType::PyClassmethod => Self {
                classmethod: true,
                ..Self::NONE
            },
            DirectiveObjectType::PyStaticmethod => Self {
                staticmethod: true,
                ..Self::NONE
            },
            DirectiveObjectType::PyDecoratorMethod => Self {
                decorator: true,
                ..Self::NONE
            },
            _ => unreachable!("for_directive called with a non-py-method-family object type"),
        }
    }
}

/// Parses a `.. py:method::` body: its option block, then its content.
///
/// `forced.classmethod`/`forced.staticmethod` come from the legacy
/// `.. classmethod::`/`.. staticmethod::` directive-name aliases (which are
/// just `py:method` with the matching flag implied); they are OR-ed with any
/// flag the body's own `:classmethod:`/`:staticmethod:` option lines set, so
/// the alias spelling and the explicit option spelling compose rather than
/// conflict. `forced.decorator` comes from `.. decoratormethod::` the same
/// way, but — like `py:function`'s `forced_decorator` in
/// [`parse_py_function`] — has no explicit `:decorator:` option to OR
/// against, since real Sphinx doesn't define one.
pub(crate) fn parse_py_method(
    signatures: NonEmptyVector<String>,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    forced: ForcedMethodFlags,
) -> DomainObjectBody {
    let parsed =
        parse_object_body::<MethodOptions>("py:method", invocation, section_levels, diagnostics);
    let options = parsed.options;
    DomainObjectBody::PyMethod {
        flags: parsed.flags,
        is_classmethod: options.has(MethodFlag::Classmethod) || forced.classmethod,
        is_staticmethod: options.has(MethodFlag::Staticmethod) || forced.staticmethod,
        is_abstractmethod: options.has(MethodFlag::Abstractmethod),
        is_async: options.has(MethodFlag::Async),
        module: options.module,
        signatures,
        is_decorator: forced.decorator,
        body: parsed.content,
    }
}

/// The options `.. py:method::` takes beyond the object-description flags:
/// `:classmethod:`, `:staticmethod:`, `:abstractmethod:`, `:async:`, and the
/// `:module:` every `py` object takes.
#[derive(Debug, Default, PartialEq, Eq)]
struct MethodOptions {
    flags: BTreeSet<MethodFlag>,
    module: Option<String>,
}

impl MethodOptions {
    /// Whether the author wrote `flag`.
    fn has(&self, flag: MethodFlag) -> bool {
        self.flags.contains(&flag)
    }
}

/// One of `.. py:method::`'s own valueless options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MethodFlag {
    Classmethod,
    Staticmethod,
    Abstractmethod,
    Async,
}

directive_options! {
    /// The options `.. py:method::` takes: Sphinx's `PyMethod`'s.
    enum MethodOption {
        /// `:classmethod:`.
        Classmethod => (["classmethod"], Flag, "Marks the method as a class method."),
        /// `:staticmethod:`.
        Staticmethod => (["staticmethod"], Flag, "Marks the method as a static method."),
        /// `:abstractmethod:`, or Sphinx's `:abstract:` spelling of it.
        Abstractmethod => (["abstractmethod", "abstract"], Flag, "Marks the method as abstract."),
        /// `:async:`.
        Async => (["async"], Flag, "Marks the method as a coroutine."),
        _ => (["final"], Flag, "Marks the method as final."),
        _ => (["canonical"], Text, "The object's name where it is defined, if documented elsewhere."),;
        Py(PyObjectOption),
        Description(DescriptionOption),
    }
}

impl ObjectOptions for MethodOptions {
    type Option = MethodOption;

    fn read(&mut self, option: MethodOption, flags: &mut DescriptionFlags) {
        let flag = match option {
            MethodOption::Classmethod => MethodFlag::Classmethod,
            MethodOption::Staticmethod => MethodFlag::Staticmethod,
            MethodOption::Abstractmethod => MethodFlag::Abstractmethod,
            MethodOption::Async => MethodFlag::Async,
            MethodOption::Py(PyObjectOption::Module(module)) => {
                self.module = Some(module);
                return;
            }
            MethodOption::Description(option) => {
                flags.set(option.flag());
                return;
            }
        };
        self.flags.insert(flag);
    }
}

/// `.. py:method::`'s entry among the domain objects.
pub(in crate::directives) const METHOD_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["method"],
    doc: "Describes a method of a Python class.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <MethodOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// `.. py:classmethod::`'s entry among the domain objects.
pub(in crate::directives) const CLASSMETHOD_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["classmethod"],
    doc: "Describes a class method of a Python class.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <MethodOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// `.. py:staticmethod::`'s entry among the domain objects.
pub(in crate::directives) const STATICMETHOD_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["staticmethod"],
    doc: "Describes a static method of a Python class.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <MethodOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// `.. py:decoratormethod::`'s entry among the domain objects.
pub(in crate::directives) const DECORATOR_METHOD_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["decoratormethod"],
    doc: "Describes a method of a Python class used as a decorator.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <MethodOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

#[cfg(test)]
mod tests {
    use super::super::super::body::test_support::read_options;
    use super::*;
    use crate::parse_document;
    use rinx_ast::{Directive, Node};

    #[test]
    fn test_method_options_read_all_four_flags() {
        // Given
        let body = [
            ":classmethod:",
            ":staticmethod:",
            ":abstractmethod:",
            ":async:",
            "",
            "Does it.",
        ];

        // When
        let (options, _, unrecognized) = read_options::<MethodOptions>(&body);

        // Then
        assert_eq!(
            options,
            MethodOptions {
                flags: BTreeSet::from([
                    MethodFlag::Classmethod,
                    MethodFlag::Staticmethod,
                    MethodFlag::Abstractmethod,
                    MethodFlag::Async,
                ]),
                module: None,
            }
        );
        assert!(unrecognized.is_empty());
    }
    #[test]
    fn test_method_options_read_module_between_flags() {
        // Given — `:module:` interleaved with the flag options, proving both
        // recognition and order-independence.
        let body = [
            ":classmethod:",
            ":module: multiprocessing.managers",
            ":async:",
            "Does it.",
        ];

        // When
        let (options, _, _) = read_options::<MethodOptions>(&body);

        // Then
        assert_eq!(
            options,
            MethodOptions {
                flags: BTreeSet::from([MethodFlag::Classmethod, MethodFlag::Async]),
                module: Some("multiprocessing.managers".to_string()),
            }
        );
    }
    #[test]
    fn test_method_options_read_nothing_from_a_plain_body() {
        // Given
        let body = ["Does the thing."];

        // When
        let (options, _, unrecognized) = read_options::<MethodOptions>(&body);

        // Then
        assert_eq!(options, MethodOptions::default());
        assert!(unrecognized.is_empty());
    }
    #[test]
    fn test_method_options_leave_an_option_sphinx_does_not_give_a_method() {
        // Given
        let body = [":type: int"];

        // When
        let (_, _, unrecognized) = read_options::<MethodOptions>(&body);

        // Then
        assert_eq!(unrecognized, ["type"]);
    }
    #[test]
    fn test_parse_creates_py_method_domain_object() {
        // Given
        let input = ".. py:method:: greet(self, name)\n\n   Greets the given name.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            flags: _,
                            signatures,
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            is_decorator,
                            module: _,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signatures.as_slice(), ["greet(self, name)"]);
            assert!(!is_classmethod);
            assert!(!is_staticmethod);
            assert!(!is_abstractmethod);
            assert!(!is_async);
            assert!(!is_decorator);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_py_method_with_classmethod_and_abstractmethod_options() {
        // Given
        let input = ".. py:method:: create(cls)\n   :classmethod:\n   :abstractmethod:\n\n   Creates an instance.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(*is_classmethod);
            assert!(!is_staticmethod);
            assert!(*is_abstractmethod);
            assert!(!is_async);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_py_method_options_in_any_order_with_no_body() {
        // Given — async before staticmethod, and no docstring body
        let input = ".. py:method:: run()\n   :async:\n   :staticmethod:";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(!is_classmethod);
            assert!(*is_staticmethod);
            assert!(!is_abstractmethod);
            assert!(*is_async);
            assert!(body.is_empty());
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_classmethod_alias_directive_forces_classmethod_flag() {
        // Given — the legacy `.. classmethod::` directive spelling (the shape
        // CPython's `zoneinfo` docs use for `ZoneInfo.clear_cache`), a bare
        // name under the default `py` domain
        let input =
            ".. classmethod:: ZoneInfo.clear_cache(*, only_keys=None)\n\n   Clear the cache.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — it parses as a `py:method` with `is_classmethod` forced on
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            flags: _,
                            signatures,
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            is_decorator,
                            module: _,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(
                signatures.as_slice(),
                ["ZoneInfo.clear_cache(*, only_keys=None)"]
            );
            assert!(*is_classmethod);
            assert!(!is_staticmethod);
            assert!(!is_abstractmethod);
            assert!(!is_async);
            assert!(!is_decorator);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_staticmethod_alias_directive_forces_staticmethod_flag() {
        // Given — the legacy `.. staticmethod::` directive spelling
        let input = ".. staticmethod:: Greeter.default_name()\n\n   The default name.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — it parses as a `py:method` with `is_staticmethod` forced on
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            flags: _,
                            signatures,
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            is_decorator,
                            module: _,
                            body,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert_eq!(signatures.as_slice(), ["Greeter.default_name()"]);
            assert!(!is_classmethod);
            assert!(*is_staticmethod);
            assert!(!is_abstractmethod);
            assert!(!is_async);
            assert!(!is_decorator);
            assert_eq!(body.len(), 1);
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_classmethod_alias_composes_with_explicit_abstractmethod_option() {
        // Given — the alias directive name forces `classmethod`, and an
        // explicit `:abstractmethod:` option line in the body is still parsed
        // and OR-ed in on top of it
        let input = ".. classmethod:: validate(cls, name)\n   :abstractmethod:\n\n   Validate.";

        // When
        let doc = parse_document("test.rst", input);

        // Then — both flags are set
        assert_eq!(doc.nodes.len(), 1);
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object:
                        DomainObjectBody::PyMethod {
                            is_classmethod,
                            is_staticmethod,
                            is_abstractmethod,
                            is_async,
                            ..
                        },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(*is_classmethod);
            assert!(!is_staticmethod);
            assert!(*is_abstractmethod);
            assert!(!is_async);
        } else {
            panic!("Expected PyMethod, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_decoratormethod_alias_directive_forces_is_decorator_flag() {
        // Given — the `py:method` counterpart, nested inside a class the way
        // real decorator-producing methods are documented
        let input =
            ".. class:: Traits\n\n   .. decoratormethod:: register(cls)\n\n      Registers cls.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::PyClass { body, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            let method = body.iter().find_map(|node| match node {
                Node::Directive {
                    directive:
                        Directive::DomainObject {
                            object: method @ DomainObjectBody::PyMethod { .. },
                            ..
                        },
                    ..
                } => Some(method),
                _ => None,
            });
            if let Some(DomainObjectBody::PyMethod {
                signatures,
                is_classmethod,
                is_staticmethod,
                is_decorator,
                ..
            }) = method
            {
                assert_eq!(signatures.as_slice(), ["register(cls)"]);
                assert!(!is_classmethod);
                assert!(!is_staticmethod);
                assert!(*is_decorator);
            } else {
                panic!("Expected a nested PyMethod, got {method:?}");
            }
        } else {
            panic!("Expected PyClass, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_py_class_with_nested_py_method() {
        // Given — a `py:method` nested inside a `py:class` body, indented
        // like any other nested directive (e.g. `py:data` inside a table).
        let input = ".. py:class:: Greeter\n\n   A greeter.\n\n   .. py:method:: greet(self, name)\n\n      Greets the given name.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::PyClass { body, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(body.iter().any(|node| matches!(
                node,
                Node::Directive {
                    directive: Directive::DomainObject {
                        object: DomainObjectBody::PyMethod { .. },
                        ..
                    },
                    ..
                }
            )));
        } else {
            panic!("Expected PyClass, got {:?}", doc.nodes[0]);
        }
    }
    #[test]
    fn test_parse_py_exception_with_nested_py_method() {
        // Given — a `py:method` nested inside a `py:exception` body, indented
        // like any other nested directive.
        let input = ".. py:exception:: GreeterError\n\n   Raised when greeting fails.\n\n   .. py:method:: reason(self)\n\n      Returns the failure reason.";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        if let Node::Directive {
            directive:
                Directive::DomainObject {
                    object: DomainObjectBody::PyException { body, .. },
                    ..
                },
            ..
        } = &doc.nodes[0]
        {
            assert!(body.iter().any(|node| matches!(
                node,
                Node::Directive {
                    directive: Directive::DomainObject {
                        object: DomainObjectBody::PyMethod { .. },
                        ..
                    },
                    ..
                }
            )));
        } else {
            panic!("Expected PyException, got {:?}", doc.nodes[0]);
        }
    }
}
