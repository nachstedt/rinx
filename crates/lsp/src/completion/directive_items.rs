//! The completion items a directive name, option name or option value is
//! offered, from the parser's directive specs.
//!
//! The server keeps no list of directives of its own: the names, options and
//! values are the specs' (`rinx_parser::directive_specs`,
//! `domain_directive_specs`, an [`EntitySpec`] per type of the schema), the
//! very records the parser reads a block by — so completion cannot offer a
//! directive or option the parser does not take.
//!
//! `.. entity-update::` is the one directive whose options depend on the
//! project: besides `:strict:`, it takes the fields of the entities its
//! argument matches, resolved against the project index as the build
//! resolves them (`rinx_analyzer::matched_entities`). A relation's value is
//! the other: its ids are the project's entities, which `entity_id_items`
//! lists.

use std::ops::Range;

use lsp_types::{
    Command, CompletionItem, CompletionItemKind, CompletionItemTag, CompletionTextEdit,
    Documentation, InsertTextFormat, InsertTextMode, TextEdit,
};
use rinx_ast::{Domain, EntityId, EntityUpdateSource, SourceFormat, UpdateTarget, find_spelling};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_parser::{
    ContentRule, DirectiveSpec, EntitySpec, OptionSpec, OptionSupport, OptionValue, ParseCtx,
    RelationTargets, directive_spec, directive_specs, directive_spelling, domain_directive_specs,
    substitution_directive_spec,
};

use super::directive_context::{
    DirectiveContext, FenceNameContext, FenceRest, NameContext, OptionContext, ValueContext,
    WrittenDirective, list_item_at, value_item_at,
};
use super::entity_id_items::{TargetTypes, entity_id_items};
use super::file_items::file_items;

/// What a document's directives are resolved against: its project's default
/// domain, entity schema and index.
pub struct DirectiveVocabulary<'a> {
    /// The domain of an unqualified directive name.
    pub domain: Domain,
    /// The entity types, each a directive.
    pub schema: &'a EntitySchema,
    /// The entities an `.. entity-update::` may match.
    pub index: &'a ProjectIndex,
    /// What the text at the cursor is written in: a few options are taken in
    /// one format only.
    pub format: SourceFormat,
    /// The files and directories in the directory a path names, as a document
    /// writes it (see [`super::file_items`]).
    pub files: &'a dyn Fn(&str) -> Vec<String>,
}

/// How a client takes a completion's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormat {
    /// As it is written.
    Plain,
    /// As a snippet, with tab stops: a client announcing
    /// `textDocument.completion.completionItem.snippetSupport`.
    Snippet,
}

/// How a client takes a directive's completion items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemStyle {
    /// How it takes their text.
    pub format: TextFormat,
    /// Whether it asks for completion again when an item says to, by the
    /// `editor.action.triggerSuggest` command: the VS Code extension, which
    /// passes the `reopenCompletion` initialization option. An option
    /// written with a value to come says to when its values complete.
    pub reopens: bool,
}

/// The command reopening completion in a client whose [`ItemStyle`]
/// reopens: VS Code's own, which its language client runs as it is.
const REOPEN_COMPLETION: &str = "editor.action.triggerSuggest";

/// The items completing `context`, where `position` turns a character index
/// on the line into the protocol's position, and `style` says how the client
/// takes them — and whether the list was cut, so the editor should ask again
/// as the text is typed.
#[must_use]
pub fn directive_items(
    context: &DirectiveContext,
    vocabulary: &DirectiveVocabulary<'_>,
    position: &dyn Fn(usize) -> lsp_types::Position,
    style: ItemStyle,
) -> (Vec<CompletionItem>, bool) {
    let range = |characters: &Range<usize>| {
        lsp_types::Range::new(position(characters.start), position(characters.end))
    };
    let entity_specs: Vec<EntitySpec<'_>> = vocabulary
        .schema
        .types()
        .iter()
        .map(EntitySpec::new)
        .collect();
    match context {
        DirectiveContext::Name(name) => (
            name_items(
                vocabulary.domain,
                &entity_specs,
                range(&name.replace),
                &|written, spec| name_insertion(written, spec, name, style.format),
            ),
            false,
        ),
        DirectiveContext::Fence(name) => (
            fence_name_items(
                name,
                vocabulary.domain,
                &entity_specs,
                range(&name.replace),
                style.format,
            ),
            false,
        ),
        DirectiveContext::Argument(argument) => (
            file_items(&argument.typed, range(&argument.replace), vocabulary.files),
            false,
        ),
        DirectiveContext::Option(option) => {
            let Some(spec) = resolve(&option.directive, vocabulary, &entity_specs) else {
                return (Vec::new(), false);
            };
            let items = option_items(
                option,
                &spec,
                &update_fields(&option.directive, &spec, vocabulary, &entity_specs),
                range(&option.replace),
                (vocabulary.format, style.reopens),
            );
            (items, false)
        }
        DirectiveContext::Value(value) => {
            with_value_option(value, vocabulary, |option, accepted| match option.value {
                OptionValue::EntityIds(_) => {
                    entity_id_items(value, accepted, vocabulary.index, vocabulary.schema, &range)
                }
                OptionValue::Path => {
                    let typed: String = value.value.chars().take(value.cursor).collect();
                    let (replace, _) = value_item_at(value, false);
                    (file_items(&typed, range(&replace), vocabulary.files), false)
                }
                other => (value_items(value, other, &range), false),
            })
            .unwrap_or_default()
        }
    }
}

/// The entity id the cursor is on in `context`'s value when the option is a
/// relation, and the characters it covers on the line — `None` for any
/// other option, or an item that is no id.
#[must_use]
pub fn relation_target_at(
    context: &ValueContext,
    vocabulary: &DirectiveVocabulary<'_>,
) -> Option<(Range<usize>, EntityId)> {
    with_value_option(context, vocabulary, |option, _| {
        matches!(option.value, OptionValue::EntityIds(_)).then(|| list_item_at(context).0)
    })
    .flatten()
    .and_then(|characters| {
        let item: String = context
            .value
            .chars()
            .skip(characters.start - context.value_start)
            .take(characters.len())
            .collect();
        Some((characters, EntityId::new(&item).ok()?))
    })
}

/// `answer` asked of the option whose value `context` is on, and of the
/// types its targets may have when it is a relation (see [`TargetTypes`]) —
/// or `None` when the directive or the option is unknown.
fn with_value_option<R>(
    context: &ValueContext,
    vocabulary: &DirectiveVocabulary<'_>,
    answer: impl FnOnce(&OptionSpec<'_>, &TargetTypes<'_>) -> R,
) -> Option<R> {
    let entity_specs: Vec<EntitySpec<'_>> = vocabulary
        .schema
        .types()
        .iter()
        .map(EntitySpec::new)
        .collect();
    let spec = resolve(&context.directive, vocabulary, &entity_specs)?;
    let written = spec.option_spelling(&context.option);
    if let Some(option) = spec
        .option_specs()
        .find(|option| written.is_some_and(|written| option.is_spelled(written)))
    {
        let accepted = match option.value {
            OptionValue::EntityIds(targets) => vec![targets],
            _ => Vec::new(),
        };
        return Some(answer(option, &accepted));
    }
    let fields = update_fields(&context.directive, &spec, vocabulary, &entity_specs);
    let written = find_spelling(
        &context.option,
        fields.iter().flat_map(|field| field.option.names()),
    )?;
    let field = fields
        .iter()
        .find(|field| field.option.is_spelled(written))?;
    Some(answer(field.option, &field.target_types))
}

/// The spec of the directive written as `directive`: a substitution
/// definition's inner directive's, a built-in's, a domain object's or scope
/// directive's, or an entity type's.
fn resolve<'s>(
    directive: &WrittenDirective,
    vocabulary: &DirectiveVocabulary<'_>,
    entity_specs: &'s [EntitySpec<'s>],
) -> Option<DirectiveSpec<'s>> {
    if directive.in_substitution {
        return substitution_directive_spec(&directive.name).copied();
    }
    let ctx = ParseCtx::with_domain(vocabulary.domain).with_schema(vocabulary.schema);
    let name = directive_spelling(&directive.name, &ctx)?;
    directive_spec(&name, vocabulary.domain)
        .copied()
        .or_else(|| {
            entity_specs
                .iter()
                .map(EntitySpec::spec)
                .find(|spec| spec.names.contains(&name.as_str()))
        })
}

/// One item per name a directive is written as where `domain` is the
/// default domain: every directive of the table, every domain directive by
/// its bare name where that resolves to it and by its qualified one, and
/// every entity type. Choosing one writes what `insertion` says.
fn name_items(
    domain: Domain,
    entity_specs: &[EntitySpec<'_>],
    range: lsp_types::Range,
    insertion: &dyn Fn(&str, &DirectiveSpec<'_>) -> (String, InsertTextFormat),
) -> Vec<CompletionItem> {
    let mut named: Vec<(String, DirectiveSpec<'_>)> = Vec::new();
    for spec in directive_specs() {
        named.extend(spec.names.iter().map(|name| (name.to_string(), *spec)));
    }
    for (spec_domain, spec) in domain_directive_specs() {
        for name in spec.names {
            if spec_domain == domain || spec_domain == Domain::Std {
                named.push((name.to_string(), *spec));
            }
            named.push((format!("{spec_domain}:{name}"), *spec));
        }
    }
    for entity_spec in entity_specs {
        let spec = entity_spec.spec();
        named.extend(spec.names.iter().map(|name| (name.to_string(), spec)));
    }
    named
        .into_iter()
        .map(|(name, spec)| {
            let insertion = insertion(&name, &spec);
            name_item(name, spec.doc, insertion, range)
        })
        .collect()
}

/// The item completing the directive name `name`, which is `doc`, over `range`
/// by writing `insertion`.
fn name_item(
    name: String,
    doc: &str,
    (new_text, written_as): (String, InsertTextFormat),
    range: lsp_types::Range,
) -> CompletionItem {
    CompletionItem {
        label: name,
        kind: Some(CompletionItemKind::KEYWORD),
        detail: Some(doc.to_string()),
        insert_text_format: Some(written_as),
        insert_text_mode: (written_as == InsertTextFormat::SNIPPET)
            .then_some(InsertTextMode::ADJUST_INDENTATION),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range, new_text })),
        ..CompletionItem::default()
    }
}

/// The items completing a directive name behind a fence: those of
/// [`name_items`], and `eval-rst`, which is no directive, but between colons.
fn fence_name_items(
    context: &FenceNameContext,
    domain: Domain,
    entity_specs: &[EntitySpec<'_>],
    range: lsp_types::Range,
    format: TextFormat,
) -> Vec<CompletionItem> {
    let mut items = name_items(domain, entity_specs, range, &|name, spec| {
        let takes_argument = spec.arguments.takes_any();
        let takes_content = spec.content != ContentRule::Refused;
        fence_insertion(name, takes_argument, takes_content, context, format)
    });
    if !context.fence.starts_with(':') {
        let insertion = fence_insertion(EVAL_RST, false, true, context, format);
        items.push(name_item(
            EVAL_RST.to_string(),
            "reStructuredText.",
            insertion,
            range,
        ));
    }
    items
}

/// The name behind a fence whose content is reStructuredText.
pub(super) const EVAL_RST: &str = "eval-rst";

/// What completing the directive name `name` behind a fence writes: the name,
/// then its `}` unless it is written already, and, as a snippet, a tab stop for
/// the argument and the content, and the closing fence.
fn fence_insertion(
    name: &str,
    takes_argument: bool,
    takes_content: bool,
    context: &FenceNameContext,
    format: TextFormat,
) -> (String, InsertTextFormat) {
    let plain = InsertTextFormat::PLAIN_TEXT;
    match (context.rest, format) {
        (FenceRest::Closed, _) => return (name.to_string(), plain),
        (FenceRest::Argument, _) => return (format!("{name}}}"), plain),
        (FenceRest::Nothing, TextFormat::Plain) => {
            let after = if takes_argument { " " } else { "" };
            return (format!("{name}}}{after}"), plain);
        }
        (FenceRest::Nothing, TextFormat::Snippet) => {}
    }
    let FenceNameContext { fence, margin, .. } = context;
    let argument = if takes_argument { " $1" } else { "" };
    let below = if takes_content {
        format!("\n{margin}$0\n{margin}{fence}")
    } else {
        format!("\n{margin}{fence}$0")
    };
    (
        format!("{name}}}{argument}{below}"),
        InsertTextFormat::SNIPPET,
    )
}

/// What completing the name `name` of `spec` writes: the name, then the
/// `::` unless it is written already, and — as a snippet — a tab stop for
/// the argument and the content's first line, relative to the marker.
fn name_insertion(
    name: &str,
    spec: &DirectiveSpec<'_>,
    context: &NameContext,
    format: TextFormat,
) -> (String, InsertTextFormat) {
    let space = if context.needs_space { " " } else { "" };
    if context.closed {
        return (format!("{space}{name}"), InsertTextFormat::PLAIN_TEXT);
    }
    let takes_argument = spec.arguments.takes_any();
    if format == TextFormat::Plain {
        let after = if takes_argument { " " } else { "" };
        return (
            format!("{space}{name}::{after}"),
            InsertTextFormat::PLAIN_TEXT,
        );
    }
    let argument = if takes_argument { " $1" } else { "" };
    let body = if spec.content == ContentRule::Refused {
        "$0"
    } else {
        "\n\n   $0"
    };
    (
        format!("{space}{name}::{argument}{body}"),
        InsertTextFormat::SNIPPET,
    )
}

/// A field an `.. entity-update::` may change, how many of the matched
/// types declare it, and — for a relation — the targets it takes under each
/// of them.
struct UpdateField<'s> {
    option: &'s OptionSpec<'s>,
    declared_by: usize,
    target_types: Vec<RelationTargets<'s>>,
}

/// The fields `directive` takes beyond its listed options when it is an
/// `.. entity-update::`: those of the types its argument matches — every
/// type's, when it matches none — each once, the ones every matched type
/// declares first.
fn update_fields<'s>(
    directive: &WrittenDirective,
    spec: &DirectiveSpec<'_>,
    vocabulary: &DirectiveVocabulary<'_>,
    entity_specs: &'s [EntitySpec<'s>],
) -> Vec<UpdateField<'s>> {
    let updates = [
        EntityUpdateSource::EntityUpdate,
        EntityUpdateSource::NeedExtend,
    ];
    if !spec.accepts_further
        || !updates
            .iter()
            .any(|source| spec.names.contains(&source.as_str()))
    {
        return Vec::new();
    }
    let matched_types: Vec<&str> = UpdateTarget::read(&directive.argument)
        .map(|target| {
            rinx_analyzer::matched_entities(&target, vocabulary.index, vocabulary.schema)
                .iter()
                .filter_map(|id| vocabulary.index.entities.get(id))
                .map(|record| record.type_name.as_str())
                .collect()
        })
        .unwrap_or_default();
    let types: Vec<&EntitySpec<'s>> = entity_specs
        .iter()
        .filter(|entity_spec| {
            matched_types.is_empty()
                || entity_spec
                    .spec()
                    .names
                    .iter()
                    .any(|name| matched_types.contains(name))
        })
        .collect();
    let mut fields: Vec<UpdateField<'s>> = Vec::new();
    for entity_spec in &types {
        for option in entity_spec.updatable_fields() {
            let target_types = match option.value {
                OptionValue::EntityIds(targets) => Some(targets),
                _ => None,
            };
            match fields
                .iter_mut()
                .find(|field| field.option.name == option.name)
            {
                Some(field) => {
                    field.declared_by += 1;
                    field.target_types.extend(target_types);
                }
                None => fields.push(UpdateField {
                    option,
                    declared_by: 1,
                    target_types: target_types.into_iter().collect(),
                }),
            }
        }
    }
    fields.sort_by_key(|field| std::cmp::Reverse(field.declared_by));
    fields
}

/// One item per option `spec` takes and the block does not already hold —
/// after a mode sign only an `.. entity-update::`'s list fields, which are
/// the ones a sign applies to — each reopening completion when `reopens` and
/// its values complete. `format` is what the block is written in.
fn option_items(
    context: &OptionContext,
    spec: &DirectiveSpec<'_>,
    fields: &[UpdateField<'_>],
    range: lsp_types::Range,
    (format, reopens): (SourceFormat, bool),
) -> Vec<CompletionItem> {
    let listed = spec
        .option_specs()
        .filter(|option| context.mode.is_none() && option.is_taken_in(format));
    let most = fields.first().map_or(0, |field| field.declared_by);
    let further = fields
        .iter()
        .filter(|field| context.mode.is_none() || takes_mode_sign(field.option.value))
        .map(|field| (field.option, field.declared_by < most));
    listed
        .map(|option| (option, false))
        .chain(further)
        .filter(|(option, _)| {
            !option.names().any(|name| {
                context
                    .written
                    .iter()
                    .any(|written| written.to_lowercase() == name.to_lowercase())
            })
        })
        .map(|(option, partial)| {
            let mut item = option_item(option, partial, context.closed, range);
            if reopens && !context.closed && completes_values(option.value) {
                item.command = Some(Command::new(
                    String::new(),
                    REOPEN_COMPLETION.to_string(),
                    None,
                ));
            }
            item
        })
        .collect()
}

/// Whether an `.. entity-update::` field of `value` takes a mode sign: a
/// list, or a relation — whose targets the build adds to and removes from
/// whatever number it takes.
fn takes_mode_sign(value: OptionValue<'_>) -> bool {
    value.is_list() || matches!(value, OptionValue::EntityIds(_))
}

/// Whether an option's `value` completes: a choice of words, a relation's
/// entity ids, or the path of a file.
fn completes_values(value: OptionValue<'_>) -> bool {
    matches!(
        value,
        OptionValue::Choice(_)
            | OptionValue::Declared(_)
            | OptionValue::DeclaredList(_)
            | OptionValue::EntityIds(_)
            | OptionValue::Path
    )
}

/// The item completing `option`'s name over `range`: its canonical name, the
/// closing `:` unless it is written, and the space before a value. An option
/// this build does not implement is marked so and listed last, as is a field
/// only some of an update's matched types declare (`partial`).
fn option_item(
    option: &OptionSpec<'_>,
    partial: bool,
    closed: bool,
    range: lsp_types::Range,
) -> CompletionItem {
    let new_text = match (closed, option.value) {
        (true, _) => option.name.to_string(),
        (false, OptionValue::Flag) => format!("{}:", option.name),
        (false, _) => format!("{}: ", option.name),
    };
    let (documentation, tags, rank) = match option.support {
        OptionSupport::Supported => (None, None, u8::from(partial)),
        OptionSupport::Unsupported { advice } => {
            let refusal = "Not supported by this build, which ignores it.";
            let text = advice.map_or_else(
                || refusal.to_string(),
                |advice| format!("{refusal} {advice}"),
            );
            (
                Some(Documentation::String(text)),
                Some(vec![CompletionItemTag::DEPRECATED]),
                2,
            )
        }
    };
    let aliases = !option.aliases.is_empty();
    CompletionItem {
        label: option.name.to_string(),
        kind: Some(CompletionItemKind::PROPERTY),
        detail: Some(option.doc.to_string()),
        documentation,
        tags,
        sort_text: Some(format!("{rank}{}", option.name)),
        filter_text: aliases.then(|| option.names().collect::<Vec<_>>().join(" ")),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range, new_text })),
        ..CompletionItem::default()
    }
}

/// One item per word an option of `value` is offered — for a list, the
/// words the list does not hold yet, each replacing the item at the cursor.
fn value_items(
    context: &ValueContext,
    value: OptionValue<'_>,
    range: &dyn Fn(&Range<usize>) -> lsp_types::Range,
) -> Vec<CompletionItem> {
    let words: Vec<&str> = match value {
        OptionValue::Choice(words) => words(),
        OptionValue::Declared(words) | OptionValue::DeclaredList(words) => {
            words.iter().map(String::as_str).collect()
        }
        _ => return Vec::new(),
    };
    let (replace, listed) = value_item_at(context, value.is_list());
    words
        .into_iter()
        .filter(|word| !listed.contains(word))
        .map(|word| CompletionItem {
            label: word.to_string(),
            kind: Some(CompletionItemKind::ENUM_MEMBER),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range: range(&replace),
                new_text: word.to_string(),
            })),
            ..CompletionItem::default()
        })
        .collect()
}

#[cfg(test)]
mod name_tests;
#[cfg(test)]
mod option_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod value_tests;
