//! Parsing a named prose section inside an entity.
//!
//! A section is recognised only where its type declares it, which is what
//! makes `.. verification-criteria::` a real construct inside a `.. req::` and
//! a diagnosed mistake anywhere else. The alternative — recognising the name
//! everywhere — would let a typo'd section silently render as nothing, which
//! is the degradation this whole diagnostic set exists to catch.

use rinx_ast::{Diagnostic, DiagnosticCode, Directive};

use crate::context::ParseCtx;

use super::body::DirectiveContent;
use super::invocation::{DirectiveInvocation, ParseState};

/// Parses a section sub-directive, whose name some type of the schema declares
/// a section by.
///
/// Returns a node — and a diagnostic — also when it was written in the wrong
/// place, because a section outside an entity would otherwise become an
/// unknown directive and render as nothing at all.
pub(in crate::directives) fn parse_entity_section(
    invocation: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Directive {
    let name = invocation.name;
    let written = invocation.ctx.directive(name);
    let argument = invocation.argument(0).trim();
    let mistake = match invocation.ctx.enclosing_entity {
        // Inside an entity, but this type declares no such section. Worth
        // saying so precisely: the author is likelier to have mistyped a name
        // than to have meant a directive that does not exist.
        Some(entity_type) if entity_type.section(name).is_none() => Some((
            DiagnosticCode::EntityUnknownSection,
            format!(
                "`{written}` is not a section of `{}`",
                invocation.ctx.directive(entity_type.name.as_str())
            ),
        )),
        // An argument on a section is a mistake worth naming: a section takes
        // its content from its body, so text on the marker line would vanish.
        Some(_) if !argument.is_empty() => Some((
            DiagnosticCode::EntityMalformedArgument,
            format!("`{written}` takes no argument, but {argument:?} was given"),
        )),
        Some(_) => None,
        None => Some((
            DiagnosticCode::EntitySectionOutsideEntity,
            format!("`{written}` is a section of an entity type, and means nothing outside one"),
        )),
    };
    if let Some((code, message)) = mistake {
        state
            .diagnostics
            .push(Diagnostic::at(code, message, invocation.span));
    }

    // Outside any enclosing entity, so a section written inside a section is
    // not recognised as one: sections are one level deep, and a nested one has
    // no rendering that means anything.
    let content = invocation.content();
    let content = DirectiveContent {
        ctx: content.ctx.outside_entity(),
        ..content
    };
    Directive::EntitySection {
        name: name.to_string(),
        body: content.parse(state.section_levels, state.diagnostics),
        span: invocation.span,
    }
}

/// Reports whether any type in the schema declares a section called `name`.
///
/// The test that separates "a section in the wrong place", which is worth a
/// diagnostic, from "a directive this build does not implement", which is not
/// this module's business.
pub(super) fn declares_section_anywhere(name: &str, ctx: &ParseCtx<'_>) -> bool {
    ctx.schema
        .types()
        .iter()
        .any(|entity_type| entity_type.section(name).is_some())
}

#[cfg(test)]
mod tests;
