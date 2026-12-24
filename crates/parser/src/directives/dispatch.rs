//! What a directive's name means, and handing a directive to the interpreter
//! of its kind — the domain-object family via [`super::domains`], an entity
//! type or section via the schema, every directive the table in
//! [`super::spec`] spells through its entry there.
//!
//! Nothing here knows how a directive is written. The reader of a syntax
//! (`super::rst_block`) asks [`resolve_directive`] what a name means, splits
//! the block by the [`DirectiveSpec`] it answers with, and has the
//! [`DirectiveInvocation`] interpreted by [`interpret_directive`].

use std::borrow::Cow;

use rinx_ast::{Directive, Node, Span, find_spelling};
use rinx_entity::EntityType;

use crate::context::ParseCtx;

use super::domains::object_type::{DirectiveObjectType, object_spec, resolve_domain_object_type};
use super::domains::parse_domain_object;
use super::entity::parse_entity;
use super::entity_section::{declares_section_anywhere, parse_entity_section};
use super::entity_spec::EntitySpec;
use super::error_node::unknown_directive;
use super::invocation::{DirectiveInvocation, ParseState, single};
use super::mistyped::{known_names_alike, probably_meant};
use super::scope::{ScopeDirective, parse_scope_directive, resolve_scope_directive};
use super::spec::{DirectiveSpec, RegisteredDirective, registered_directive};

/// A directive's name, and what it means at one place of a document.
pub(in crate::directives) struct ResolvedDirective<'n, 's> {
    /// The name it is known by, or as written when it is not.
    pub(in crate::directives) name: Cow<'n, str>,
    kind: DirectiveKind<'s>,
}

/// What a directive's name can mean.
enum DirectiveKind<'s> {
    /// A domain object: whether a bare name is one depends on the default
    /// domain.
    DomainObject(DirectiveObjectType),
    /// An entity of a type the schema declares.
    Entity(&'s EntityType),
    /// A directive of the table.
    Registered(&'static RegisteredDirective),
    /// One moving the scope the names after it are read in.
    Scope(ScopeDirective),
    /// A section some entity type of the schema declares, wherever it stands.
    EntitySection,
    /// Nothing this build knows.
    Unknown,
}

/// What the directive written as `written` means where `ctx` stands: one this
/// build implements or the project's schema declares, in any letter case, as
/// docutils and Sphinx lower a directive's name — see [`find_spelling`].
pub(in crate::directives) fn resolve_directive<'n, 'c>(
    written: &'n str,
    ctx: &ParseCtx<'c>,
) -> ResolvedDirective<'n, 'c> {
    if let Some(kind) = find_directive(written, ctx) {
        return ResolvedDirective {
            name: Cow::Borrowed(written),
            kind,
        };
    }
    find_spelling(written, known_names_alike(written, ctx))
        .and_then(|name| Some((name, find_directive(name, ctx)?)))
        .map_or(
            ResolvedDirective {
                name: Cow::Borrowed(written),
                kind: DirectiveKind::Unknown,
            },
            |(name, kind)| ResolvedDirective {
                name: Cow::Owned(name.to_string()),
                kind,
            },
        )
}

/// What the directive called `name`, exactly so, means, or `None` when it is
/// none.
///
/// The kinds' names are disjoint but for those a schema declares, which it may
/// not take from the others.
fn find_directive<'c>(name: &str, ctx: &ParseCtx<'c>) -> Option<DirectiveKind<'c>> {
    if let Some(object_type) = resolve_domain_object_type(name, ctx.default_domain) {
        return Some(DirectiveKind::DomainObject(object_type));
    }
    let schema = ctx.schema;
    if let Some(entity_type) = schema.entity_type(name) {
        return Some(DirectiveKind::Entity(entity_type));
    }
    if let Some(directive) = registered_directive(name) {
        return Some(DirectiveKind::Registered(directive));
    }
    if let Some(scope) = resolve_scope_directive(name, ctx.default_domain) {
        return Some(DirectiveKind::Scope(scope));
    }
    declares_section_anywhere(name, ctx).then_some(DirectiveKind::EntitySection)
}

/// Whether `name`, exactly so, is a directive this build implements, or one
/// the project's schema declares.
pub(super) fn is_known_directive(name: &str, ctx: &ParseCtx<'_>) -> bool {
    find_directive(name, ctx).is_some()
}

/// The name the directive written as `written` is known by where `ctx` stands,
/// or `None` when it is none — see [`resolve_directive`].
#[must_use]
pub fn directive_spelling(written: &str, ctx: &ParseCtx<'_>) -> Option<String> {
    let directive = resolve_directive(written, ctx);
    (!matches!(directive.kind, DirectiveKind::Unknown)).then(|| directive.name.into_owned())
}

impl ResolvedDirective<'_, '_> {
    /// Calls `read` with the spec a reader splits the directive's block by.
    ///
    /// An entity section and an unknown directive have none: what stands
    /// beside the name is their argument and every line below it content, none
    /// of which is judged.
    pub(in crate::directives) fn with_spec<R>(
        &self,
        read: impl FnOnce(Option<&DirectiveSpec<'_>>) -> R,
    ) -> R {
        match self.kind {
            DirectiveKind::DomainObject(object_type) => read(Some(object_spec(object_type))),
            DirectiveKind::Entity(entity_type) => read(Some(&EntitySpec::new(entity_type).spec())),
            DirectiveKind::Registered(directive) => read(Some(directive.spec)),
            DirectiveKind::Scope(scope) => read(Some(scope.spec())),
            DirectiveKind::EntitySection | DirectiveKind::Unknown => read(None),
        }
    }
}

/// The nodes `directive` yields, `invocation` being its block split by its
/// spec.
///
/// An unknown one becomes [`Directive::Unknown`] — reported as
/// `directive.unknown` and drawn as a visible error block, and what the
/// benchmark counts as an unsupported directive.
pub(in crate::directives) fn interpret_directive(
    directive: &ResolvedDirective<'_, '_>,
    invocation: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    match directive.kind {
        DirectiveKind::DomainObject(object_type) => single(Directive::DomainObject {
            object: parse_domain_object(
                object_type,
                invocation,
                state.section_levels,
                state.diagnostics,
            ),
        }),
        DirectiveKind::Entity(entity_type) => single(parse_entity(entity_type, invocation, state)),
        DirectiveKind::Registered(directive) => (directive.interpret)(invocation, state),
        DirectiveKind::Scope(scope) => single(parse_scope_directive(scope, invocation)),
        DirectiveKind::EntitySection => single(parse_entity_section(invocation, state)),
        DirectiveKind::Unknown => single(unknown_directive(
            invocation,
            &probably_meant(invocation.name, &invocation.ctx),
            state.diagnostics,
        )),
    }
}

/// Records `opening`, the line a directive opens on, as where each directive
/// among `nodes`, which it yielded, was written —
/// its definition's lines, and where an editor's preview places it. A node a
/// nested parse already placed keeps its own lines: a splicing directive's
/// content was written where it stands, not on that line.
pub(in crate::directives) fn record_where_written(
    nodes: &mut [Node],
    opening: Option<Span>,
    ctx: &ParseCtx<'_>,
) {
    let mut id = None;
    for node in nodes {
        if let Node::Directive {
            block: slot @ None, ..
        } = node
        {
            *slot = *id.get_or_insert_with(|| ctx.record_block_lines(opening));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Diagnostics;
    use crate::directives::invocation::DirectiveSource;
    use crate::directives::shape::{SplitBlock, invoke_directive};
    use crate::parse_document;
    use crate::section_levels::SectionLevels;
    use rinx_ast::{DiagnosticCode, Domain};
    use rinx_entity::{NoReservedNames, load_schema};

    /// The nodes and codes of the directive `name` whose content is `lines`,
    /// the first beside its name, split without a reader of reStructuredText.
    fn interpret(name: &str, lines: &[&str]) -> (Vec<Node>, Vec<DiagnosticCode>) {
        let ctx = ParseCtx::with_domain(Domain::Py);
        let directive = resolve_directive(name, &ctx);
        let mut diagnostics = Diagnostics::default();
        let block = SplitBlock {
            span: None,
            lines: lines.iter().map(ToString::to_string).collect(),
            first_line: 0,
            argument_column: 0,
            indent: 0,
            argument_lines: 0..0,
            options: Vec::new(),
            option_lines: 0..0,
            content_start: 0,
            source: DirectiveSource::new(&[]),
        };
        let invocation = directive.with_spec(|spec| {
            invoke_directive(&directive.name, spec, block, &mut diagnostics, &ctx)
        });
        let mut state = ParseState {
            section_levels: &mut SectionLevels::default(),
            diagnostics: &mut diagnostics,
        };
        let nodes = interpret_directive(&directive, &invocation, &mut state);
        (nodes, diagnostics.iter().map(|d| d.code).collect())
    }

    #[test]
    fn test_directive_spelling_answers_with_the_known_name() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        assert_eq!(directive_spelling("note", &ctx).as_deref(), Some("note"));
        assert_eq!(directive_spelling("NOTE", &ctx).as_deref(), Some("note"));
        assert_eq!(
            directive_spelling("C:Function", &ctx).as_deref(),
            Some("c:function")
        );
        assert_eq!(directive_spelling("Typo", &ctx), None);
        // Bare only in its default domain, as in lower case.
        assert_eq!(directive_spelling("Macro", &ctx), None);
    }

    #[test]
    fn test_resolve_directive_answers_with_the_known_name_or_the_one_written() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        for (written, known) in [
            ("NOTE", Some("note")),
            ("Py:Function", Some("py:function")),
            ("Typo", None),
        ] {
            // When
            let directive = resolve_directive(written, &ctx);

            // Then
            assert_eq!(directive.name, known.unwrap_or(written));
            assert_eq!(
                matches!(directive.kind, DirectiveKind::Unknown),
                known.is_none(),
                "{written}"
            );
        }
    }

    #[test]
    fn test_with_spec_hands_over_the_shape_of_every_kind_that_has_one() {
        // Given
        let schema = load_schema(
            r#"
            [[entity_type]]
            name = "req"

              [[entity_type.section]]
              name = "rationale"
            "#,
            &NoReservedNames,
        )
        .expect("the test schema should load");
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_schema(&schema);

        for (name, has_spec) in [
            ("function", true),
            ("req", true),
            ("note", true),
            ("py:currentmodule", true),
            ("rationale", false),
            ("typo", false),
        ] {
            // When
            let directive = resolve_directive(name, &ctx);

            // Then
            assert_eq!(
                directive.with_spec(|spec| spec.is_some()),
                has_spec,
                "{name}"
            );
            assert_eq!(
                matches!(directive.kind, DirectiveKind::EntitySection),
                name == "rationale"
            );
        }
    }

    #[test]
    fn test_record_where_written_places_every_unplaced_directive_at_one_recorded_marker() {
        // Given — two directives from no source line, and a paragraph
        let recorder = crate::syntax_recorder::SyntaxRecorder::default();
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_syntax_recorder(&recorder);
        let marker = rinx_ast::Span::new(
            rinx_ast::Position::new(4, 1),
            rinx_ast::Position::new(4, 20),
        );
        let namespace = || Node::directive(Directive::CNamespace { namespace: None });
        let mut nodes = vec![namespace(), Node::paragraph(Vec::new()), namespace()];

        // When
        record_where_written(&mut nodes, Some(marker), &ctx);

        // Then — one row, shared by both directives; the paragraph is left
        let map = recorder.into_source_map();
        let id = nodes[0].block().expect("the first directive is placed");
        assert_eq!(nodes[2].block(), Some(id));
        assert_eq!(map.block_lines(id), Some(marker));
        assert_eq!(nodes[1].block(), None);
    }

    #[test]
    fn test_record_where_written_keeps_a_directive_placed_by_a_nested_parse() {
        // Given — a directive already placed, as a spliced fragment's is
        let recorder = crate::syntax_recorder::SyntaxRecorder::default();
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_syntax_recorder(&recorder);
        let own = rinx_ast::Span::new(
            rinx_ast::Position::new(9, 1),
            rinx_ast::Position::new(9, 12),
        );
        let placed = ctx.record_block_lines(Some(own));
        let mut nodes = vec![Node::Directive {
            directive: Directive::CNamespace { namespace: None },
            block: placed,
        }];

        let marker = rinx_ast::Span::new(
            rinx_ast::Position::new(2, 1),
            rinx_ast::Position::new(2, 20),
        );

        // When
        record_where_written(&mut nodes, Some(marker), &ctx);

        // Then
        let map = recorder.into_source_map();
        assert_eq!(nodes[0].block(), placed);
        assert_eq!(map.block_lines(placed.expect("placed")), Some(own));
    }

    #[test]
    fn test_interpret_directive_needs_no_restructuredtext() {
        // Given / When — as from the fence "```{Note} Some text."
        let (nodes, codes) = interpret("Note", &["Some text."]);

        // Then
        let written = parse_document("test.rst", ".. note:: Some text.");
        assert_eq!(nodes, written.nodes);
        assert!(codes.is_empty());
    }

    #[test]
    fn test_interpret_directive_refuses_a_section_title_as_from_restructuredtext() {
        // Given / When
        let (nodes, codes) = interpret("note", &["Title", "=====", "", "Some text."]);

        // Then
        let written = parse_document("test.rst", ".. note:: Title\n   =====\n\n   Some text.");
        assert_eq!(nodes, written.nodes);
        let expected: Vec<_> = written.diagnostics.iter().map(|d| d.code).collect();
        assert!(!expected.is_empty());
        assert_eq!(codes, expected);
    }
}
