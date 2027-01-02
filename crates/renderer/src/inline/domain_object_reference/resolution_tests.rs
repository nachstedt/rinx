//! Resolution and object-type-aliasing tests for
//! [`super::render_inline_domain_object_reference`] — the scope-fallback
//! cases live in [`super::scope_tests`].

use super::*;
use crate::link::LinkState;
use crate::test_support::{names_mut, seen};
use rinx_ast::TargetSearchOrder;
use rinx_index::ProjectIndex;

#[test]
fn test_render_inline_domain_object_reference_resolved_py_domain() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Function),
        "greet",
        "api.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
            name: "greet",
            display: "greet",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"reference internal\""));
    assert!(html.contains("href=\"api.html#py:function:greet\""));
    assert!(html.contains("class=\"xref py function docutils literal\""));
    assert!(html.contains(">greet<"));
}

#[test]
fn test_render_inline_domain_object_reference_resolved_c_domain() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Function),
        "add",
        "api.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Function),
            name: "add",
            display: "add",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("href=\"api.html#c:function:add\""));
    assert!(html.contains("class=\"xref c function docutils literal\""));
}

#[test]
fn test_render_inline_domain_object_reference_keeps_call_parens_in_the_text_only() {
    // Given — the two halves the parser split apart for
    // `docs/dev/known_bugs.md` #1's `` :c:func:`Py_TYPE()` ``: a paren-free `name`
    // to key the lookup by, and a `display` that still reads as a call.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Function),
        "Py_TYPE",
        "c-api/object.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Function),
            name: "Py_TYPE",
            display: "Py_TYPE()",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "c-api/refcounting.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then — the anchor is built from the resolved, paren-free name,
    // while the reader still sees the parens.
    assert!(html.contains("href=\"object.html#c:function:Py_TYPE\""));
    assert!(html.contains(">Py_TYPE()</code>"));
    assert!(broken_links.is_empty());
}

#[test]
fn test_render_inline_domain_object_reference_resolved_c_macro() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Macro),
        "MAX",
        "api.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
            name: "MAX",
            display: "MAX",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("href=\"api.html#c:macro:MAX\""));
    assert!(html.contains("class=\"xref c macro docutils literal\""));
}

#[test]
fn test_render_inline_domain_object_reference_resolves_exc_role_to_class_definition() {
    // Given — CPython's `xmlrpc.client.rst` defines `Fault` via
    // `.. class::` but references it via `:exc:`.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Class),
        "Fault",
        "xmlrpc.client.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
            name: "Fault",
            display: "Fault",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then — resolved, and the anchor matches the actual definition's
    // object type (`class`), not the role that referenced it (`exc`).
    assert!(broken_links.is_empty());
    assert!(html.contains("class=\"reference internal\""));
    assert!(html.contains("href=\"xmlrpc.client.html#py:class:Fault\""));
}

#[test]
fn test_render_inline_domain_object_reference_resolves_c_func_role_to_macro_definition() {
    // Given — CPython's `c-api/gcsupport.rst` defines the function-like
    // macro `Py_VISIT` via `.. c:macro::` but references it via `:c:func:`.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Macro),
        "Py_VISIT",
        "gcsupport.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Function),
            name: "Py_VISIT",
            display: "Py_VISIT",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then — resolved, anchored on the definition's own object type, and
    // the role/definition disagreement recorded as a soft mismatch.
    assert!(broken_links.is_empty());
    assert!(html.contains("href=\"gcsupport.html#c:macro:Py_VISIT\""));
    assert_eq!(object_type_mismatches.len(), 1);
    assert_eq!(
        object_type_mismatches[0].requested_type,
        ObjectType::C(rinx_ast::CObjectType::Function)
    );
    assert_eq!(
        object_type_mismatches[0].resolved_type,
        ObjectType::C(rinx_ast::CObjectType::Macro)
    );
}

#[test]
fn test_render_inline_domain_object_reference_resolves_c_macro_role_to_function_definition() {
    // Given — the reverse direction: `Py_REFCNT` is defined
    // `.. c:function::` in `c-api/refcounting.rst` and referenced via
    // `:c:macro:` from `c-api/structures.rst`.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Function),
        "Py_REFCNT",
        "refcounting.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
            name: "Py_REFCNT",
            display: "Py_REFCNT",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(broken_links.is_empty());
    assert!(html.contains("href=\"refcounting.html#c:function:Py_REFCNT\""));
    assert_eq!(object_type_mismatches.len(), 1);
}

#[test]
fn test_render_inline_domain_object_reference_does_not_alias_unrelated_object_types() {
    // Given — `Fault` is defined only as a `py:function`, which has no
    // role-alias relationship with `py:exception`.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Function),
        "Fault",
        "api.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Exception),
            name: "Fault",
            display: "Fault",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"broken-link\""));
    assert_eq!(broken_links.len(), 1);
}

#[test]
fn test_render_inline_domain_object_reference_broken_link_for_c_macro() {
    // Given
    let index = ProjectIndex::default();
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
            name: "MISSING",
            display: "MISSING",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"broken-link\""));
    assert!(html.contains(">MISSING<"));
    assert_eq!(
        broken_links,
        vec![BrokenLink {
            kind: BrokenLinkKind::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Macro),
                case_variants: Vec::new(),
            },
            target: "MISSING".to_string(),
            span: None,
        }]
    );
}

#[test]
fn test_render_inline_domain_object_reference_resolved_py_module() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Module),
        "greetings",
        "api.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
            name: "greetings",
            display: "greetings",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"reference internal\""));
    assert!(html.contains("href=\"api.html#py:module:greetings\""));
    assert!(html.contains("class=\"xref py module docutils literal\""));
    assert!(html.contains(">greetings<"));
}

#[test]
fn test_render_inline_domain_object_reference_resolved_py_data_via_data_and_const_roles() {
    // Given — a single `.. py:data::` definition registered under its
    // canonical `ObjectType::Py(PyObjectType::Data)` key.
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Data),
        "DEFAULT_TIMEOUT",
        "api.rst",
    );

    // When — both `:py:data:` and `:py:const:` roles parse down to the
    // same `ObjectType`, so rendering either must resolve identically.
    let mut data_html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut data_html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
            name: "DEFAULT_TIMEOUT",
            display: "DEFAULT_TIMEOUT",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );
    let mut const_html = String::new();
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut const_html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Data),
            name: "DEFAULT_TIMEOUT",
            display: "DEFAULT_TIMEOUT",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert_eq!(data_html, const_html);
    assert!(data_html.contains("class=\"reference internal\""));
    assert!(data_html.contains("href=\"api.html#py:data:DEFAULT_TIMEOUT\""));
    assert!(data_html.contains("class=\"xref py data docutils literal\""));
}

#[test]
fn test_render_inline_domain_object_reference_broken_link_when_missing() {
    // Given
    let index = ProjectIndex::default();
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
            name: "missing",
            display: "missing",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"broken-link\""));
    assert!(html.contains(">missing<"));
    assert_eq!(
        broken_links,
        vec![BrokenLink {
            kind: BrokenLinkKind::DomainObjectReference {
                object_type: ObjectType::Py(rinx_ast::PyObjectType::Function),
                case_variants: Vec::new(),
            },
            target: "missing".to_string(),
            span: None,
        }]
    );
}

#[test]
fn test_render_inline_domain_object_reference_missed_by_case_names_the_spelling() {
    // Given — `PyObject_Malloc` referenced as `pyobject_malloc`
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::C(rinx_ast::CObjectType::Function),
        "PyObject_Malloc",
        "c-api/memory.rst",
    );
    let mut html = String::new();
    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();

    // When
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::C(rinx_ast::CObjectType::Function),
            name: "pyobject_malloc",
            display: "pyobject_malloc",
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(&index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut broken_links,
            object_type_mismatches: &mut object_type_mismatches,
        },
        &rinx_scope::Scope::default(),
    );

    // Then
    assert!(html.contains("class=\"broken-link\""));
    assert_eq!(
        broken_links,
        vec![BrokenLink {
            kind: BrokenLinkKind::DomainObjectReference {
                object_type: ObjectType::C(rinx_ast::CObjectType::Function),
                case_variants: vec!["PyObject_Malloc".to_string()],
            },
            target: "pyobject_malloc".to_string(),
            span: None,
        }]
    );
}

/// Renders a resolved `` :mod:`name` `` against `index` from `doc.rst`.
fn render_module_reference(index: &ProjectIndex, name: &str) -> String {
    let mut html = String::new();
    render_inline_domain_object_reference(
        &mut LinkWriter::new(&mut html, LinkState::Outside),
        DomainObjectRef {
            object_type: ObjectType::Py(rinx_ast::PyObjectType::Module),
            name,
            display: name,
            link: true,
            search_order: TargetSearchOrder::LeastQualifiedFirst,
            span: None,
            inventory: &rinx_ast::InventorySelector::Any,
        },
        &DomainObjectResolver::new(seen(index)),
        "doc.rst",
        &mut DomainObjectDiagnostics {
            broken_links: &mut Vec::new(),
            object_type_mismatches: &mut Vec::new(),
        },
        &rinx_scope::Scope::default(),
    );
    html
}

/// An index defining the module `name` in `library/abc.rst` with `entry`'s
/// options.
fn index_with_module(name: &str, entry: rinx_index::ModuleEntry) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Module),
        name,
        &entry.doc_path,
    );
    names_mut(&mut index)
        .modules
        .insert(rinx_ast::ObjectName::new(name), entry);
    index
}

#[test]
fn test_module_link_title_is_just_the_name_without_options() {
    // Given
    let entry = rinx_index::ModuleEntry::new("library/abc.rst");

    // When / Then
    assert_eq!(module_link_title("abc", &entry), "abc");
}

#[test]
fn test_module_link_title_joins_every_option_in_sphinxs_order() {
    // Given
    let entry = rinx_index::ModuleEntry {
        synopsis: Some("Windows registry access.".to_string()),
        platform: Some("Windows".to_string()),
        deprecated: true,
        ..rinx_index::ModuleEntry::new("library/winreg.rst")
    };

    // When / Then — synopsis, then deprecation, then platform
    assert_eq!(
        module_link_title("winreg", &entry),
        "winreg: Windows registry access. (deprecated) (Windows)"
    );
}

#[test]
fn test_module_link_title_skips_a_missing_synopsis() {
    // Given
    let entry = rinx_index::ModuleEntry {
        platform: Some("Unix".to_string()),
        ..rinx_index::ModuleEntry::new("library/posix.rst")
    };

    // When / Then
    assert_eq!(module_link_title("posix", &entry), "posix (Unix)");
}

#[test]
fn test_a_resolved_module_link_carries_the_synopsis_as_its_title() {
    // Given — the synopsis is plain text, so its markup is escaped, not run
    let index = index_with_module(
        "abc",
        rinx_index::ModuleEntry {
            synopsis: Some("Abstract base classes according to :pep:`3119` & more.".to_string()),
            ..rinx_index::ModuleEntry::new("library/abc.rst")
        },
    );

    // When
    let html = render_module_reference(&index, "abc");

    // Then
    assert!(html.contains(
        "href=\"library/abc.html#py:module:abc\" \
         title=\"abc: Abstract base classes according to :pep:`3119` &amp; more.\""
    ));
}

#[test]
fn test_a_module_link_titles_the_name_as_the_definition_spelled_it() {
    // Given
    let index = index_with_module(
        "ConfigParser",
        rinx_index::ModuleEntry::new("library/configparser.rst"),
    );

    // When
    let html = render_module_reference(&index, "ConfigParser");

    // Then
    assert!(html.contains("title=\"ConfigParser\""));
}

#[test]
fn test_a_link_to_anything_but_a_module_has_no_title() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(rinx_ast::PyObjectType::Function),
        "greet",
        "api.rst",
    );

    // When
    let html = module_title_attribute(
        &index,
        ObjectType::Py(rinx_ast::PyObjectType::Function),
        "greet",
        "api.rst",
    );

    // Then
    assert_eq!(html, "");
}
