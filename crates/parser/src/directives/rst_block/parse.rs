//! Reading the directive a line of reStructuredText opens.

use rinx_ast::Node;

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::dispatch::{interpret_directive, record_where_written, resolve_directive};
use crate::directives::invocation::{DirectiveSource, ParseState};
use crate::directives::placed_text::PlacedText;
use crate::indent::indent_width;
use crate::section_levels::SectionLevels;

use super::body::collect_directive_body;
use super::marker::read_directive_marker;
use super::marker_syntax::record_marker_syntax;
use super::reader::{RstBlock, read_directive_block};
use super::substitution_definition::try_parse_substitution_definition;

/// Parses the directive whose marker is `lines[i]`, returning the lines it
/// consumed and the nodes it yields, each directive among them placed at the
/// marker; `None` when the line is no directive marker.
pub(crate) fn try_parse_directive(
    lines: &[&str],
    i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Vec<Node>)> {
    let (consumed, mut nodes) = read_directive(lines, i, section_levels, diagnostics, ctx)?;
    record_where_written(&mut nodes, ctx.line_span(i, lines[i].trim_end()), ctx);
    Some((consumed, nodes))
}

/// Reads the directive whose marker is `lines[i]`, unplaced: see
/// [`try_parse_directive`].
fn read_directive(
    lines: &[&str],
    i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Vec<Node>)> {
    // Asked first, as in docutils: a definition's marker, `.. |name| inner::`,
    // is no directive name at all.
    if let Some((consumed, directive)) =
        try_parse_substitution_definition(lines, i, diagnostics, ctx)
    {
        return Some((consumed, vec![Node::directive(directive)]));
    }

    let line = lines[i].trim_end();
    let marker = read_directive_marker(line, ctx)?;
    let body = collect_directive_body(lines, i + 1, indent_width(line));
    let consumed = 1 + body.consumed;
    record_marker_syntax(line, i, &marker, &body, ctx);

    let directive = resolve_directive(marker.name, ctx);
    let block = RstBlock {
        index: i,
        span: ctx.line_span(i, line),
        argument: PlacedText::after(line, marker.end),
        body: &body,
        source: DirectiveSource::new(&lines[i..i + consumed]),
    };
    let invocation = directive
        .with_spec(|spec| read_directive_block(&directive.name, spec, &block, diagnostics, ctx));
    let mut state = ParseState {
        section_levels,
        diagnostics,
    };
    let nodes = interpret_directive(&directive, &invocation, &mut state);
    Some((consumed, nodes))
}

#[cfg(test)]
mod tests;
