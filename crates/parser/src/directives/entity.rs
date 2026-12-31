//! Parsing an instance of a project-declared entity type.
//!
//! Everything the schema can decide is decided here, while the source position
//! of each option is still in hand: unknown options, values outside their
//! declared type, missing required attributes and relations, sections that the
//! type does not declare or that appear too often. What survives into the AST
//! has already been validated, so no later phase re-checks the schema.
//!
//! The body is parsed by the ordinary block parser under a context carrying
//! the enclosing type, and only *then* partitioned into sections. Doing it
//! that way buys indentation handling, nesting, span rebasing and error
//! resilience for free, instead of a bespoke splitter that would have to
//! reimplement all four.

use std::collections::BTreeMap;

use rinx_ast::{
    AttributeValue, Diagnostic, DiagnosticCode, Directive, EntityBody, EntityId, EntitySection,
    Named, Node, Span,
};
use rinx_entity::{EntityType, ID_OPTION, IdContext};

use super::entity_fields::{
    apply_defaults, collect_relation_targets, describe_options, report_id_pattern,
    report_missing_attributes, report_relation_cardinality, store_attribute,
};
use super::options::OptionLine;
use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::{DirectiveInvocation, ParseState};
use crate::section_levels::SectionLevels;

/// Parses a directive of `entity_type`, split by the type's [`EntitySpec`],
/// into an [`EntityBody`].
///
/// What tells it from others of its type in the same document is the source
/// line it stands on, which makes a generated id unique within the document
/// without depending on the entity's content.
///
/// An entity's content takes no section titles, as sphinx-needs parses a
/// need's content with `match_titles=False` — the invocation's default.
///
/// [`EntitySpec`]: super::entity_spec::EntitySpec
pub(in crate::directives) fn parse_entity(
    entity_type: &EntityType,
    invocation: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Directive {
    let ParseState {
        section_levels,
        diagnostics,
    } = state;
    let discriminator = invocation.span.map_or(0, |span| span.start.line);
    let argument = invocation.argument(0);
    let directive_span = invocation.span;
    let ctx = &invocation.ctx;
    let option_lines = &invocation.options;

    let mut attributes = BTreeMap::new();
    collect_argument_attributes(
        entity_type,
        argument,
        directive_span,
        &mut attributes,
        diagnostics,
        ctx,
    );
    let (relations, relation_spans) =
        collect_options(entity_type, option_lines, &mut attributes, diagnostics, ctx);
    apply_defaults(entity_type, &mut attributes);
    report_missing_attributes(entity_type, &attributes, directive_span, diagnostics, ctx);
    report_relation_cardinality(entity_type, &relations, directive_span, diagnostics, ctx);

    let id = determine_id(
        entity_type,
        option_lines,
        &attributes,
        discriminator,
        directive_span,
        diagnostics,
        ctx,
    );
    // An explicit id is pointed at where it was written; a composed or
    // generated one exists only as the directive, so that is what is named.
    let id_line = option_lines.iter().find(|line| line.name == ID_OPTION);
    let id_span = id_line.map_or(directive_span, |line| line.span(ctx));
    report_id_pattern(entity_type, &id, id_span, diagnostics, ctx);
    // Only an id written as the `:id:` value has characters of its own; one
    // the line failed to give is composed or generated, as the others are. One
    // that an escape writes has those of the escape, which a rename refuses.
    let written_id = ctx.record_name(
        id_line
            .filter(|line| line.value == id.as_str())
            .and_then(|line| line.written_span(ctx)),
    );

    let content = invocation.content();
    let sections = parse_sections(
        &EnclosingEntity {
            entity_type,
            id: &id,
        },
        &content.lines,
        0,
        directive_span,
        section_levels,
        diagnostics,
        &content.ctx,
    );

    Directive::Entity(Box::new(EntityBody {
        type_name: entity_type.name.to_string(),
        id: Named::new(id, written_id),
        attributes,
        relations,
        sections,
        span: directive_span,
        relation_spans,
    }))
}

/// Fills the attributes the directive's argument maps onto.
fn collect_argument_attributes(
    entity_type: &EntityType,
    argument: &str,
    span: Option<Span>,
    attributes: &mut BTreeMap<String, AttributeValue>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    match entity_type.argument.map_argument(argument) {
        Ok(pairs) => {
            for (field, text) in pairs {
                // A field named by `argument.fields` is a declared attribute:
                // the schema loader refused the type otherwise.
                if let Some(schema) = entity_type.attribute(&field) {
                    store_attribute(schema, &field, &text, span, attributes, diagnostics);
                }
            }
        }
        Err(error) => diagnostics.push(Diagnostic::at(
            DiagnosticCode::EntityMalformedArgument,
            format!("`{}`: {error}", ctx.directive(entity_type.name.as_str())),
            span,
        )),
    }
}

/// Reads every `:option:` line, returning the relations among them and the
/// line each was written on.
fn collect_options(
    entity_type: &EntityType,
    option_lines: &[OptionLine],
    attributes: &mut BTreeMap<String, AttributeValue>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (BTreeMap<String, Vec<EntityId>>, BTreeMap<String, Span>) {
    let mut relations: BTreeMap<String, Vec<EntityId>> = BTreeMap::new();
    let mut relation_spans: BTreeMap<String, Span> = BTreeMap::new();

    for line in option_lines {
        let span = line.span(ctx);
        if line.name == ID_OPTION {
            // Read separately by `determine_id`, which needs it before the
            // attributes it may be derived from are complete.
            continue;
        }
        if let Some(schema) = entity_type.attribute(&line.name) {
            store_attribute(
                schema,
                &line.name,
                &line.value,
                span,
                attributes,
                diagnostics,
            );
        } else if entity_type.relation(&line.name).is_some() {
            relations.insert(
                line.name.clone(),
                collect_relation_targets(&line.value, span, diagnostics),
            );
            ctx.record_listed_ids(span, line.listed_ids(ctx));
            if let Some(span) = span {
                relation_spans.insert(line.name.clone(), span);
            }
        } else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::EntityUnknownAttribute,
                format!(
                    "`{}` has no option `:{}:`; it accepts {}",
                    ctx.directive(entity_type.name.as_str()),
                    line.name,
                    describe_options(entity_type)
                ),
                span,
            ));
        }
    }

    (relations, relation_spans)
}

/// Determines the entity's id, degrading to a generated one on failure.
///
/// A parse that could not determine an id still yields an entity: this parser
/// is the live-preview path too, and refusing to produce a node would take the
/// whole document's remaining content with it.
fn determine_id(
    entity_type: &EntityType,
    option_lines: &[OptionLine],
    attributes: &BTreeMap<String, AttributeValue>,
    discriminator: u32,
    span: Option<Span>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> EntityId {
    let doc_path = ctx.doc_path;
    let explicit = option_lines
        .iter()
        .find(|line| line.name == ID_OPTION)
        .map(|line| line.value.as_str());
    let context = IdContext {
        explicit,
        attributes,
        type_name: entity_type.name.as_str(),
        doc_path,
        discriminator,
    };
    match entity_type.id.derive(&context) {
        Ok(id) => id,
        Err(error) => {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::EntityInvalidId,
                format!("`{}`: {error}", ctx.directive(entity_type.name.as_str())),
                span,
            ));
            fallback_id(entity_type.name.as_str(), doc_path, discriminator)
        }
    }
}

/// A last-resort id for an entity whose own id could not be determined.
///
/// Derived the same deterministic way a generated id is, so a document that
/// fails this way still parses to the same AST every time — which a Bazel
/// action output must.
fn fallback_id(type_name: &str, doc_path: &str, discriminator: u32) -> EntityId {
    let unusable = BTreeMap::new();
    let context = IdContext {
        explicit: None,
        attributes: &unusable,
        type_name,
        doc_path,
        discriminator,
    };
    rinx_entity::IdSpec::default()
        .derive(&context)
        .unwrap_or_else(|_| {
            EntityId::new("entity").expect("a constant fallback id is always legal")
        })
}

/// The entity a body is being parsed inside: what it is, and which one.
///
/// One value rather than two parameters because the two are always read
/// together and answer the same question from different sides — the type says
/// which sections are legal, the id says what an `.. entity-arch::` draws —
/// and because [`ParseCtx`] binds them as a pair.
pub(super) struct EnclosingEntity<'a> {
    pub entity_type: &'a EntityType,
    pub id: &'a EntityId,
}

/// Parses the entity's body and divides it into sections.
fn parse_sections(
    entity: &EnclosingEntity<'_>,
    body_lines: &[String],
    body_start: usize,
    directive_span: Option<Span>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<EntitySection> {
    // The id is bound as well as the type, so an `.. entity-arch::` written
    // anywhere in this body — including inside one of its sections, where the
    // *type* is deliberately cleared — knows which entity it draws. Safe to do
    // here because `determine_id` runs before this, which is the whole reason
    // this call sits where it does in the pipeline.
    let body_ctx = ctx
        .nested(body_start, 0)
        .inside_entity(entity.entity_type)
        .inside_entity_id(entity.id);
    let lines: Vec<&str> = body_lines.iter().map(String::as_str).collect();
    let nodes = parse_blocks(&lines, section_levels, diagnostics, &body_ctx);
    let sections = partition_sections(nodes);
    report_section_cardinality(
        entity.entity_type,
        &sections,
        directive_span,
        diagnostics,
        ctx,
    );
    sections
}

/// Splits a parsed body into the content section and the named ones.
///
/// Nodes before the first section directive are the content; each section
/// directive starts a new one. Document order is preserved, because that is
/// the order the default rendering follows.
fn partition_sections(nodes: Vec<Node>) -> Vec<EntitySection> {
    let mut sections: Vec<EntitySection> = Vec::new();
    let mut content: Vec<Node> = Vec::new();

    for node in nodes {
        match node {
            Node::Directive {
                directive: Directive::EntitySection { name, body, span },
                ..
            } => {
                sections.push(EntitySection::named(name, body, span));
            }
            // Body content appearing *after* a section directive joins the
            // content section rather than the section above it: a section's
            // own content is its indented body, so anything at this level
            // belongs to the entity itself.
            other => content.push(other),
        }
    }

    if !content.is_empty() {
        sections.insert(0, EntitySection::content(content));
    }
    sections
}

/// Reports sections written too few or too many times.
fn report_section_cardinality(
    entity_type: &EntityType,
    sections: &[EntitySection],
    span: Option<Span>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    for declared in &entity_type.sections {
        let written = sections
            .iter()
            .filter(|section| section.name() == Some(declared.name.as_str()))
            .count();
        if declared.required && written == 0 {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::EntityMissingRequiredSection,
                format!(
                    "`{}` requires a `{}` section",
                    ctx.directive(entity_type.name.as_str()),
                    ctx.directive(declared.name.as_str())
                ),
                span,
            ));
        }
        if !declared.multiple && written > 1 {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::EntityDuplicateSection,
                format!(
                    "`{}` was written {written} times, but `{}` declares it only once",
                    ctx.directive(declared.name.as_str()),
                    ctx.directive(entity_type.name.as_str())
                ),
                span,
            ));
        }
    }
}

#[cfg(test)]
mod relation_span_tests;
#[cfg(test)]
mod tests;
