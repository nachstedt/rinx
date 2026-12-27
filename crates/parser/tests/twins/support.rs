//! What both halves of the twin test share.

use rinx_ast::Domain;
use rinx_entity::EntitySchema;
use rinx_parser::{
    DirectiveSpec, EntitySpec, ExternalPrefix, LoadedFile, ParseFileLoader, directive_specs,
    domain_directive_specs, load_entity_schema, role_specs,
};

/// The files the twins name.
const FILES: &[(&str, &str)] = &[
    ("a.txt", "First line.\n\nLast *line*.\n"),
    ("a.csv", "x,y\n1,2\n"),
    ("a.py", "def f():\n    return 1\n"),
    ("a.puml", "A -> B\n"),
    ("needs.json", include_str!("samples/needs.json")),
];

/// Reads [`FILES`].
pub(crate) struct Files;

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let name = path.trim_start_matches('/');
        let found = FILES.iter().find(|(known, _)| *known == name);
        found
            .map(|(id, text)| LoadedFile {
                id: (*id).to_string(),
                text: (*text).to_string(),
            })
            .ok_or_else(|| format!("no file {path}"))
    }
}

/// The entity types the twins use.
pub(crate) fn schema() -> EntitySchema {
    load_entity_schema(include_str!("samples/entities.toml")).expect("a schema")
}

/// Calls `visit` with the domain, if any, and the spec of each directive there
/// is: the table's, the domain objects, the scope directives, and the entity
/// types of `schema`.
pub(crate) fn for_each_directive(
    schema: &EntitySchema,
    mut visit: impl FnMut(Option<Domain>, &DirectiveSpec<'_>),
) {
    for spec in directive_specs() {
        visit(None, spec);
    }
    for (domain, spec) in domain_directive_specs() {
        visit(Some(domain), spec);
    }
    for entity_type in schema.types() {
        visit(None, &EntitySpec::new(entity_type).spec());
    }
}

/// Calls `visit` with the names, the domains and the prefix of each role there
/// is: the table's and those of `schema`.
pub(crate) fn for_each_role(
    schema: &EntitySchema,
    mut visit: impl FnMut(&[&str], &[Domain], ExternalPrefix),
) {
    for spec in role_specs() {
        visit(spec.names, spec.domains, spec.external);
    }
    for role in schema.roles() {
        visit(&[role.name.as_str()], &[], ExternalPrefix::Unread);
    }
}

/// The name a directive called `name` of `domain` is written as anywhere.
pub(crate) fn written_name(domain: Option<Domain>, name: &str) -> String {
    domain.map_or_else(
        || name.to_string(),
        |domain| format!("{}:{name}", domain.as_str()),
    )
}
