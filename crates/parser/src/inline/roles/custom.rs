//! The roles a document defines for itself with `.. role:: name(base)`.
//!
//! Each derived role is built as the node its base builds — a `code` role as
//! [`InlineNode::Code`], a `sub`/`sup` role as [`InlineNode::Script`] — with
//! the language and classes its definition recorded. Like their bases, they
//! keep every character between the backticks and split no title.

use rinx_ast::InlineNode;

use super::script::script_node;
use crate::document_roles::{CodeRole, CustomRole};
use crate::inline::escapes::MarkedText;

/// Builds the `InlineNode` for a role the document defined with `.. role::`
/// as `definition`.
pub(crate) fn handle_custom_role(definition: CustomRole, text: &MarkedText<'_>) -> InlineNode {
    match definition {
        CustomRole::Code(CodeRole { language, classes }) => InlineNode::Code {
            text: text.marked().to_string(),
            language,
            classes,
            span: None,
        },
        CustomRole::Script { position, classes } => script_node(position, text, classes),
    }
}

#[cfg(test)]
mod tests {
    use rinx_ast::{ResolvedLanguage, ScriptPosition};

    use super::*;

    #[test]
    fn test_handle_custom_role_builds_code_from_the_definition() {
        // Given
        let language = ResolvedLanguage::parse("python").unwrap();
        let definition = CustomRole::Code(CodeRole {
            language: language.clone(),
            classes: vec!["python".to_string()],
        });

        // When
        let result = handle_custom_role(definition, &MarkedText::verbatim("print(1)"));

        // Then
        assert_eq!(
            result,
            InlineNode::Code {
                text: "print(1)".to_string(),
                language,
                classes: vec!["python".to_string()],
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_custom_role_builds_a_script_from_the_definition() {
        // Given
        let definition = CustomRole::Script {
            position: ScriptPosition::Subscript,
            classes: vec!["chem".to_string()],
        };

        // When
        let result = handle_custom_role(definition, &MarkedText::verbatim("2"));

        // Then
        assert_eq!(
            result,
            InlineNode::Script {
                position: ScriptPosition::Subscript,
                text: "2".to_string(),
                classes: vec!["chem".to_string()],
            }
        );
    }
}
