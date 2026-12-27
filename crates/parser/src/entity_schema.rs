//! Loading an entity schema with this parser's directive vocabulary
//! reserved.
//!
//! `rinx_entity` refuses a section that would shadow a built-in directive,
//! but deliberately holds no list of their names, which would drift the
//! moment one is added; the parser owns that list. This is where the two are
//! joined for a written `entities.toml`, so the build and the language
//! server refuse exactly the same schemas. (A converted sphinx-needs
//! configuration passes [`is_builtin_directive_name`] to
//! `rinx_entity::load_raw_schema` the same way.)

use rinx_entity::{EntitySchema, SchemaErrors};

use crate::is_builtin_directive_name;

/// Loads a schema from the text of an `entities.toml`.
///
/// # Errors
///
/// Every fault the schema has, including a section named like a directive
/// this parser dispatches.
pub fn load_entity_schema(text: &str) -> Result<EntitySchema, SchemaErrors> {
    rinx_entity::load_schema(text, &is_builtin_directive_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParseCtx;
    use crate::parse;
    use rinx_ast::{Directive, Domain, InlineNode, Node, SourceFormat};

    #[test]
    fn test_load_entity_schema_loads_a_valid_schema() {
        // Given
        let text = "[[entity_type]]\nname = \"req\"\n";

        // When
        let schema = load_entity_schema(text).expect("a valid schema");

        // Then
        assert!(!schema.is_empty());
    }

    #[test]
    fn test_load_entity_schema_refuses_a_section_shadowing_a_directive() {
        // Given — `note` is an admonition this parser dispatches
        let text = "[[entity_type]]\nname = \"req\"\n[[entity_type.section]]\nname = \"note\"\n";

        // When
        let errors = load_entity_schema(text).expect_err("a shadowing section");

        // Then
        assert!(errors.to_string().contains("note"), "{errors}");
    }

    /// The type names of the entities, and the roles of the references, that
    /// `source` holds.
    fn names_read(path: &str, source: &str, schema: &EntitySchema) -> Vec<String> {
        let ctx = ParseCtx::with_domain(Domain::Py).with_schema(schema);
        let nodes = parse(path, source, &ctx).document.nodes;
        let name = |node: &Node| match node {
            Node::Directive {
                directive: Directive::Entity(entity),
                ..
            } => Some(entity.type_name.clone()),
            Node::Paragraph { content, .. } => content.iter().find_map(|inline| match inline {
                InlineNode::EntityReference { role, .. } => Some(role.clone()),
                _ => None,
            }),
            _ => None,
        };
        nodes.iter().filter_map(name).collect()
    }

    /// Whether a document of either format, as `write` writes it, is read as
    /// naming `name`.
    fn is_read(name: &str, schema: &EntitySchema, write: impl Fn(SourceFormat) -> String) -> bool {
        SourceFormat::ALL.into_iter().any(|format| {
            let path = format!("a{}", format.suffix());
            names_read(&path, &write(format), schema) == [name]
        })
    }

    #[test]
    fn test_load_entity_schema_takes_exactly_the_role_names_a_document_can_write() {
        // Given
        for name in [
            "req", "a.b", "größe", "a__b", "-x", "a b", "", "a..b", "a`b",
        ] {
            // When
            let schema = load_entity_schema(&format!("[[role]]\nname = {name:?}\n"));

            // Then
            let Ok(schema) = schema else {
                assert!(["a b", "", "a..b", "a`b"].contains(&name), "{name:?}");
                continue;
            };
            let write = |format: SourceFormat| format.role(name, "R1");
            assert!(is_read(name, &schema, write), "{name:?}");
        }
    }

    #[test]
    fn test_load_entity_schema_takes_exactly_the_type_names_a_document_can_write() {
        // Given
        for name in [
            "req", "how to", "a::b", "a:", "-x-", "a b::c", "a b:", " a", "",
        ] {
            // When
            let schema = load_entity_schema(&format!("[[entity_type]]\nname = {name:?}\n"));

            // Then
            let Ok(schema) = schema else {
                assert!(["a b::c", "a b:", " a", ""].contains(&name), "{name:?}");
                continue;
            };
            let write = |format: SourceFormat| match format {
                SourceFormat::Rst => format!(".. {name}::\n   :id: R1\n"),
                SourceFormat::Markdown => format!("```{{{name}}}\n:id: R1\n```\n"),
            };
            assert!(is_read(name, &schema, write), "{name:?}");
        }
    }
}
