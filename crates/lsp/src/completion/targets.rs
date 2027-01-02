//! Completing a role's target: what the role may name, and which of those
//! the page would link from where the role is written.
//!
//! [`candidates`] lists every target of the kind the role names, from the
//! project index and the other sites' inventories, each with the spellings it
//! might be written in; [`select`] keeps those the resolver leads somewhere,
//! writes each as short as it still leads there, ranks the nearest first and
//! cuts a long list. An entity's item is documented with its fields.

mod candidates;
mod select;

use lsp_types::{CompletionItem, Documentation, MarkupContent, MarkupKind, Range};
use rinx_ast::{InlineNode, Namespace, TargetName};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_renderer::{Destination, ReferenceResolver, ReferenceTarget};

use crate::entity_hover::indexed_entity_markdown;
use crate::hover::escape_markdown;
use crate::project::Definitions;
use candidates::{Asking, candidates};

/// What a probe writes where the target being typed is, so the role reads as
/// a finished one: any name will do, since the probe asks what the role is,
/// never where it leads.
pub const PLACEHOLDER: &str = "x";

/// Whether `reference` is resolved in the scope it is written in — a domain
/// role, `:option:`, `:any:` — so completing it needs that scope.
#[must_use]
pub fn is_scoped(reference: &InlineNode) -> bool {
    matches!(
        reference,
        InlineNode::DomainObjectReference { .. }
            | InlineNode::OptionReference { .. }
            | InlineNode::AnyReference { .. }
    )
}

/// How much of a text a probe parses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeEnd {
    /// Up to the cursor's line.
    Line,
    /// Up to the next blank line: all that inline markup can span.
    Paragraph,
    /// Every line, for a templated document a cut could break.
    Document,
}

/// The text a probe of the line `line_index` of `text` parses: the lines
/// above it, `closed` in its place, and the lines below it up to `end`.
#[must_use]
pub fn probe_text(text: &str, line_index: usize, closed: &str, end: ProbeEnd) -> String {
    let mut probe = String::with_capacity(text.len());
    for (at, line) in text.lines().enumerate() {
        if at == line_index {
            probe.push_str(closed);
        } else if at < line_index
            || end == ProbeEnd::Document
            || (end == ProbeEnd::Paragraph && !line.trim().is_empty())
        {
            probe.push_str(line);
        } else {
            break;
        }
        probe.push('\n');
    }
    probe
}

/// What a target completion is asked about.
pub struct TargetQuestion<'a> {
    /// A node standing for the role being typed: the parser's reading of it,
    /// in the document `resolver` answers for when the role is resolved in
    /// its scope.
    pub reference: &'a InlineNode,
    pub resolver: &'a ReferenceResolver<'a>,
    pub index: &'a ProjectIndex,
    /// Where the project's documents wrote their definitions.
    pub definitions: Definitions<'a>,
    pub schema: &'a EntitySchema,
    /// The document being completed in.
    pub doc_path: &'a str,
    /// What the author has written of the target, after its `~` and `.`.
    pub typed: &'a str,
    /// What a completion replaces.
    pub range: Range,
}

/// The items completing the target `question` asks about, and whether the
/// answer is incomplete, so the editor asks again as the author types.
#[must_use]
pub fn target_items(question: &TargetQuestion<'_>) -> (Vec<CompletionItem>, bool) {
    let asking = Asking {
        doc_path: question.doc_path,
        absolute: question.typed.starts_with('/'),
        typed: question.typed,
    };
    let found = candidates(question.reference, question.index, question.schema, &asking);
    select::select(
        found,
        question.reference,
        question.resolver,
        question.typed,
        question.range,
        &|target| entity_documentation(target, question.index, question.schema),
        &|target, full| label_fragment(question, target, full),
    )
}

/// The fragment a label offered to a `:ref:` was written in, named from the
/// source root — `None` for any other role, and for a label its document
/// wrote itself, which the item's document already names.
fn label_fragment(
    question: &TargetQuestion<'_>,
    target: &ReferenceTarget,
    full: &str,
) -> Option<String> {
    let InlineNode::Reference { .. } = question.reference else {
        return None;
    };
    let Destination::Document { doc_path, .. } = &target.destination else {
        return None;
    };
    question.definitions.fragment_of(
        doc_path,
        &question
            .index
            .names_seen_from(&Namespace::UNNAMED)
            .target_definition(&TargetName::new(full)),
    )
}

/// What an item offering `target` documents: its fields, when it is an
/// entity, as hovering a reference to it shows them.
fn entity_documentation(
    target: &ReferenceTarget,
    index: &ProjectIndex,
    schema: &EntitySchema,
) -> Option<Documentation> {
    let Destination::Document { doc_path, .. } = &target.destination else {
        return None;
    };
    let value = indexed_entity_markdown(
        target.entity.as_ref()?,
        index,
        schema,
        &escape_markdown(doc_path),
    )?;
    Some(Documentation::MarkupContent(MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_probe_text_closes_the_line_and_drops_what_follows() {
        // When / Then
        assert_eq!(
            probe_text("a\n:ref:`in\nc\n", 1, ":ref:`x`", ProbeEnd::Line),
            "a\n:ref:`x`\n"
        );
    }

    #[test]
    fn test_probe_text_ends_a_paragraph_at_a_blank_line() {
        // When / Then
        assert_eq!(
            probe_text("a\n\nb\nc\n  \nd", 2, "x", ProbeEnd::Paragraph),
            "a\n\nx\nc\n"
        );
    }

    #[test]
    fn test_probe_text_keeps_every_line_of_a_document() {
        // When / Then
        assert_eq!(
            probe_text("a\n:ref:`in\nc", 1, ":ref:`x`", ProbeEnd::Document),
            "a\n:ref:`x`\nc\n"
        );
    }

    #[test]
    fn test_entity_documentation_shows_an_entity_s_fields_and_nothing_else() {
        // Given
        let mut index = ProjectIndex::default();
        let id = rinx_ast::EntityId::new("R_1").unwrap();
        index.entities.insert(
            id.clone(),
            rinx_index::EntityRecord {
                type_name: "req".to_string(),
                doc_path: "reqs.rst".to_string(),
                title: Some("Brakes".to_string()),
                attributes: std::collections::BTreeMap::new(),
                outgoing: std::collections::BTreeMap::new(),
                uml: std::collections::BTreeMap::new(),
                relation_spans: std::collections::BTreeMap::new(),
            },
        );
        let destination = Destination::Document {
            doc_path: "reqs.rst".to_string(),
            anchor: None,
        };
        let entity = ReferenceTarget {
            title: "Brakes".to_string(),
            destination: destination.clone(),
            entity: Some(id),
            definition: None,
        };
        let label = ReferenceTarget {
            entity: None,
            ..entity.clone()
        };

        // When
        let documented = entity_documentation(&entity, &index, EntitySchema::empty_ref());
        let undocumented = entity_documentation(&label, &index, EntitySchema::empty_ref());

        // Then
        let Some(Documentation::MarkupContent(markup)) = documented else {
            panic!("markdown documentation");
        };
        assert_eq!(markup.value, "**req** R\\_1 — Brakes\n\nreqs\\.rst");
        assert_eq!(undocumented, None);
    }

    #[test]
    fn test_is_scoped_holds_for_the_roles_resolved_in_a_scope() {
        // Given
        let any = InlineNode::AnyReference {
            display: None,
            target: "x".to_string(),
            link: true,
            span: None,
            inventory: rinx_ast::InventorySelector::Any,
            format: rinx_ast::SourceFormat::Rst,
        };
        let equation = InlineNode::EquationReference {
            label: "x".to_string(),
            link: true,
            span: None,
        };

        // When / Then
        assert!(is_scoped(&any));
        assert!(!is_scoped(&equation));
    }
}
