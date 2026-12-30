//! Fixtures the directive item tests share: a schema, an index, and the
//! contexts and items they complete.

use std::collections::BTreeMap;

use rinx_ast::EntityId;
use rinx_entity::{NoReservedNames, load_schema};
use rinx_index::EntityRecord;

use super::*;

/// A schema of two types: `req`, with a `status` choice, a `tags` choice
/// list and a `links` relation taking one target, and `spec`, with only
/// `status`.
pub(super) fn schema() -> EntitySchema {
    load_schema(
        r#"
            [[entity_type]]
            name = "req"
            label = "Requirement"

              [[entity_type.attribute]]
              name = "status"
              type = "enum"
              values = ["open", "closed"]

              [[entity_type.attribute]]
              name = "tags"
              type = "list<enum>"
              values = ["ui", "core", "docs"]

              [[entity_type.relation]]
              name = "links"

            [[entity_type]]
            name = "spec"

              [[entity_type.attribute]]
              name = "status"
              type = "enum"
              values = ["draft"]
            "#,
        &NoReservedNames,
    )
    .expect("the test schema should load")
}

/// An index holding `REQ_1`, a `req`.
pub(super) fn index() -> ProjectIndex {
    let mut index = ProjectIndex::default();
    index.entities.insert(
        EntityId::new("REQ_1").unwrap(),
        EntityRecord {
            relation_spans: BTreeMap::new(),
            type_name: "req".to_string(),
            doc_path: "a.rst".to_string(),
            title: None,
            attributes: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            uml: BTreeMap::new(),
        },
    );
    index
}

/// The labels of the items completing `context`, under the `py` default
/// domain.
pub(super) fn labels(context: &DirectiveContext) -> Vec<String> {
    items(context, TextFormat::Plain)
        .into_iter()
        .map(|item| item.label)
        .collect()
}

pub(super) fn items(context: &DirectiveContext, format: TextFormat) -> Vec<CompletionItem> {
    items_styled(
        context,
        ItemStyle {
            format,
            reopens: false,
        },
    )
}

pub(super) fn items_styled(context: &DirectiveContext, style: ItemStyle) -> Vec<CompletionItem> {
    let schema = schema();
    let index = index();
    let vocabulary = DirectiveVocabulary {
        domain: Domain::Py,
        schema: &schema,
        index: &index,
        format: SourceFormat::Rst,
        files: &|_| vec!["a.png".to_string()],
    };
    directive_items(
        context,
        &vocabulary,
        &|character| lsp_types::Position::new(0, u32::try_from(character).unwrap()),
        style,
    )
    .0
}

pub(super) fn name_context(closed: bool, needs_space: bool) -> DirectiveContext {
    DirectiveContext::Name(NameContext {
        typed: String::new(),
        replace: 3..3,
        needs_space,
        closed,
    })
}

pub(super) fn option_context(
    directive: &str,
    argument: &str,
    mode: Option<char>,
) -> DirectiveContext {
    DirectiveContext::Option(OptionContext {
        directive: WrittenDirective {
            name: directive.to_string(),
            argument: argument.to_string(),
            in_substitution: false,
        },
        mode,
        typed: String::new(),
        replace: 4..4,
        closed: false,
        written: Vec::new(),
    })
}

pub(super) fn value_context(
    directive: &str,
    option: &str,
    value: &str,
    cursor: usize,
) -> DirectiveContext {
    DirectiveContext::Value(ValueContext {
        directive: WrittenDirective {
            name: directive.to_string(),
            argument: "REQ_1".to_string(),
            in_substitution: false,
        },
        option: option.to_string(),
        value: value.to_string(),
        value_start: 10,
        cursor,
        id: None,
    })
}

pub(super) fn new_text(item: &CompletionItem) -> &str {
    match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => &edit.new_text,
        other => panic!("no plain edit: {other:?}"),
    }
}

pub(super) fn named<'i>(items: &'i [CompletionItem], label: &str) -> &'i CompletionItem {
    items
        .iter()
        .find(|item| item.label == label)
        .unwrap_or_else(|| panic!("no item `{label}`"))
}
