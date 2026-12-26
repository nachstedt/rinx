//! Interpreting the directive a fence writes.

use rinx_ast::{Node, Span};
use rinx_markdown::{Attribute, Fence};

use super::marker::FenceMarker;
use super::reader::{FenceBlock, content_lines};
use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::dispatch::{interpret_directive, record_where_written, resolve_directive};
use crate::directives::invocation::ParseState;
use crate::section_levels::SectionLevels;

/// The nodes of the directive `fence` writes, `marker` being what stands behind
/// its opening and `opening` that line. Each directive among them is placed at
/// the opening line. The `attributes` above the fence are options of it.
///
/// `ctx` is the context the lines and columns of `fence` count in.
pub(crate) fn parse_fence_directive(
    fence: &Fence<'_>,
    marker: FenceMarker<'_>,
    attributes: &[&Attribute],
    opening: Option<Span>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    // A `---` in a directive opens no front matter, wherever it stands.
    let ctx = &ctx.with_document_head(None);
    let directive = resolve_directive(marker.name, ctx);
    let block = directive.with_spec(|spec| {
        let mut block = FenceBlock::split(fence, marker, opening, spec);
        if let Some(spec) = spec {
            block.add_attributes(attributes, spec);
        }
        block
    });
    let shifts = block.shifts(ctx);
    let ctx = &ctx.with_line_shifts(&shifts);
    let invocation =
        directive.with_spec(|spec| block.invoke(&directive.name, spec, diagnostics, ctx));
    let mut state = ParseState {
        section_levels,
        diagnostics,
    };
    let mut nodes = interpret_directive(&directive, &invocation, &mut state);
    record_where_written(&mut nodes, opening, ctx);
    nodes
}

/// The blocks between the lines of `fence`, which names no directive. No
/// section starts among them, and `:heading-offset:` leaves their headings
/// alone.
///
/// `ctx` is the context the lines and columns of `fence` count in.
pub(crate) fn parse_fence_blocks(
    fence: &Fence<'_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let first_line = fence.marker.line + 1;
    let (lines, shifts) = content_lines(fence, first_line, ctx);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let ctx = ctx
        .with_line_shifts(&shifts)
        .nested(first_line, 0)
        .without_section_titles()
        .without_heading_offset();
    parse_blocks(&lines, section_levels, diagnostics, &ctx)
}

#[cfg(test)]
mod tests {
    use rinx_ast::{Directive, Position};
    use rinx_markdown::{BlockKind, Options};

    use super::*;
    use crate::directives::fence_block::read_fence_marker;
    use crate::syntax_recorder::SyntaxRecorder;

    #[test]
    fn test_parse_fence_directive_interprets_and_places_the_directive() {
        // Given
        let document = rinx_markdown::parse("```{note}\n*a*\n```\n", &Options::myst(1));
        let BlockKind::Fence(fence) = &document.blocks[0].kind else {
            panic!("a fence: {document:?}");
        };
        let marker = read_fence_marker(&fence.info).expect("a directive");
        let recorder = SyntaxRecorder::default();
        let base = ParseCtx::default().for_document("a.md");
        let ctx = base.with_syntax_recorder(&recorder);
        let opening = Some(Span {
            start: Position::new(1, 1),
            end: Position::new(1, 10),
            file: None,
        });
        let mut diagnostics = Diagnostics::default();

        // When
        let nodes = parse_fence_directive(
            fence,
            marker,
            &[],
            opening,
            &mut SectionLevels::default(),
            &mut diagnostics,
            &ctx,
        );

        // Then
        let [Node::Directive { directive, block }] = &nodes[..] else {
            panic!("one directive: {nodes:?}");
        };
        assert!(matches!(directive, Directive::Admonition { .. }));
        assert!(block.is_some());
        assert!(diagnostics.is_empty());
    }
}
