//! The block-level dispatch chain: the crate's `parse` entry points, the
//! `parse_blocks` loop each construct plugs into, and the paragraph fallback
//! every line that matches nothing else lands in.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::try_parse_directive;
use crate::document_roles::{DocumentRoles, RolesInForce};
use crate::headings::{Adornment, detect_adornment, try_parse_heading};
use crate::inline::{SourceMap, parse_inline_text_mapped};
use crate::syntax_recorder::SyntaxRecorder;
use crate::tab_expansion::{TabWidth, expand_tabs};
use crate::vertical_whitespace::vertical_whitespace_as_spaces;
use rinx_ast::{
    BlockKind, CodeLanguage, Diagnostic, DiagnosticCode, Document, Node, Span, SuppressionCodes,
    SuppressionSite,
};

use super::block_quote::try_parse_block_quote;
use super::bullet_list::try_parse_bullet_list;
use super::comment::{parse_noqa_comment, try_parse_comment};
use super::definition_list::try_parse_definition_list;
use super::doctest_block::try_parse_doctest_block;
use super::enumerated_list::try_parse_enumerated_list;
use super::line_block::try_parse_line_block;
use super::literal_block::{collect_literal_block_body, paragraph_before_literal_marker};
use super::option_list::try_parse_option_list;
use super::simple_table::try_parse_simple_table;
use super::splice::parse_spliced;
use super::table::try_parse_grid_table;
use super::target::{opens_target, try_parse_target};
use super::transition::try_parse_transition;

/// Parses an RST-formatted string into a [`Document`], beside the
/// [`rinx_ast::SourceMap`] of where its markup was written.
///
/// `ctx` says how: the default domain bare constructs resolve in, the
/// [`crate::ParseFileLoader`] a directive reads files through, the entity
/// schema, and so on. [`ParseCtx::default`] resolves in the Python domain and
/// reads no file, so a `.. csv-table::` carrying a `:file:` option reports a
/// diagnostic instead.
///
/// A build keeps only the [`Parsed::document`]: it is what the `.ast` holds,
/// and the source map is only for an editor holding this parse.
///
/// # Panics
///
/// The internal implementation uses `expect()` on an iterator that is guaranteed
/// to be non-empty by preceding checks.
#[must_use]
pub fn parse(path: &str, input: &str, ctx: &ParseCtx<'_>) -> Parsed {
    read_document(path, input, ctx, Epilog::Appended).parsed
}

/// The document [`parse`] reads from `input` under the default context,
/// with no block placed — what the tests of each construct's *structure*
/// compare, where it was written being tested through [`parse_placed`].
#[cfg(test)]
pub(crate) fn parse_document(path: &str, input: &str) -> Document {
    unplaced(&parse(path, input, &ParseCtx::default()).document)
}

/// `node` with every [`rinx_ast::BlockId`] in it dropped — see [`unplaced`].
#[cfg(test)]
pub(crate) fn unplaced_node(node: &Node) -> Node {
    let document = Document::new(String::new(), vec![node.clone()]);
    unplaced(&document).nodes.remove(0)
}

/// `document` with every [`rinx_ast::BlockId`] dropped, through its
/// serialized form: every one is a `block` field, left out when unset.
#[cfg(test)]
pub(crate) fn unplaced(document: &Document) -> Document {
    fn drop_blocks(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("block");
                fields.values_mut().for_each(drop_blocks);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(drop_blocks),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(document).expect("a document serializes");
    drop_blocks(&mut value);
    serde_json::from_value(value).expect("a document reads back")
}

/// The document [`parse`] reads from `input` under the default context, and
/// the source map beside it — what a test of where a construct was written
/// reads.
#[cfg(test)]
pub(crate) fn parse_placed(path: &str, input: &str) -> (Document, rinx_ast::SourceMap) {
    let parsed = parse(path, input, &ParseCtx::default());
    (parsed.document, parsed.source_map)
}

/// The heading `node` is: its level, its title and the lines `source_map`
/// records for it.
///
/// # Panics
///
/// When `node` is no heading.
#[cfg(test)]
pub(crate) fn placed_heading(
    node: &Node,
    source_map: &rinx_ast::SourceMap,
) -> (u8, Vec<rinx_ast::InlineNode>, Option<Span>) {
    let Node::Heading { level, text, block } = node else {
        panic!("expected a heading, found {node:?}");
    };
    (
        *level,
        text.clone(),
        block.and_then(|id| source_map.block_lines(id)),
    )
}

/// The source map [`parse`] leaves beside the document of `input` under the
/// default context — what the tests of each construct's recording read.
#[cfg(test)]
pub(crate) fn parse_source_map(path: &str, input: &str) -> rinx_ast::SourceMap {
    parse(path, input, &ParseCtx::default()).source_map
}

/// A document parsed, beside where its markup was written.
///
/// The [`Document`] is what a build writes to its `.ast`, the
/// [`rinx_ast::SourceMap`] what only an editor holding this parse can ask
/// about. Kept as a pair because the map describes this parse of this
/// document and no other.
#[derive(Debug)]
pub struct Parsed {
    pub document: Document,
    pub source_map: rinx_ast::SourceMap,
}

/// A document's beginning, parsed: the document [`parse_prefix`] read, and
/// the roles in force where the text ends.
#[derive(Debug)]
pub struct PrefixParse {
    pub document: Document,
    pub roles: RolesInForce,
}

/// What [`read_document`] read: the parse, and the roles in force at its
/// end, which only a prefix parse reports.
struct DocumentParse {
    parsed: Parsed,
    roles: RolesInForce,
}

/// Parses `input` as the beginning of a document, up to some point of it, as
/// [`parse`] parses a whole one — but without the epilog, which follows the
/// document's end — and reports the roles `.. role::` and
/// `.. default-role::` have put in force by its end.
///
/// What an editor asks at the cursor: those directives apply from where they
/// are written onwards, so the roles of the text above the cursor are the
/// ones in force there.
#[must_use]
pub fn parse_prefix(path: &str, input: &str, ctx: &ParseCtx<'_>) -> PrefixParse {
    let DocumentParse { parsed, roles } = read_document(path, input, ctx, Epilog::Left);
    PrefixParse {
        document: parsed.document,
        roles,
    }
}

/// Whether a parse appends the epilog to the document's lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Epilog {
    Appended,
    Left,
}

/// The parse both entry points share.
fn read_document(path: &str, input: &str, ctx: &ParseCtx<'_>, epilog: Epilog) -> DocumentParse {
    let mut diagnostics = Diagnostics::default();
    let input = crate::universal_newlines(input);
    let input = input.as_ref();
    // The Jinja pass runs before anything reads a line, because it decides
    // what the lines *are*. Its map is what every position below it is
    // resolved through, so the context carrying it has to be the one the whole
    // parse runs under.
    let templated = crate::templating::apply_templating(input, ctx, &mut diagnostics);
    let (input, templated_ctx) = match &templated {
        Some(source) => (source.text.as_str(), Some(ctx.templated(&source.map))),
        None => (input, None),
    };
    let ctx = templated_ctx.as_ref().unwrap_or(ctx);

    // Every construct below measures columns in the expanded text, and the
    // context tells them back in the file's own characters.
    let expansion = expand_tabs(input, TabWidth::DEFAULT);
    let tabbed_ctx = ctx.with_tab_columns(&expansion.columns);
    let ctx = &tabbed_ctx;
    let input = vertical_whitespace_as_spaces(&expansion.text);
    let all_lines: Vec<&str> = input.lines().collect();
    // The document's leading field list is metadata, not content: consuming it
    // here keeps it out of the block parser, where it would otherwise render as
    // a stray paragraph.
    let (metadata, metadata_lines) = super::docinfo::split_document_metadata(&all_lines);
    let lines = &all_lines[metadata_lines..];
    let document_ctx = ctx.nested(metadata_lines, 0).for_document(path);
    // One table per document: Sphinx forgets a `.. role::` when the document
    // ends, and it applies only from its definition onwards, which the
    // sequential block parse below gives for free.
    let document_roles = DocumentRoles::default();
    let syntax = SyntaxRecorder::default();
    let roles_ctx = document_ctx.with_document_roles(&document_roles);
    let ctx = &roles_ctx.with_syntax_recorder(&syntax);

    let mut adornment_order: Vec<Adornment> = Vec::new();

    // `rst_prolog` and `rst_epilog`, each a segment of its own around the
    // document's lines, sharing its adornment order and role table — see
    // `splice`.
    let mut nodes = parse_spliced(ctx.prolog(), &mut adornment_order, &mut diagnostics, ctx);
    nodes.extend(parse_blocks(
        lines,
        &mut adornment_order,
        &mut diagnostics,
        ctx,
    ));
    if epilog == Epilog::Appended {
        nodes.extend(parse_spliced(
            ctx.epilog(),
            &mut adornment_order,
            &mut diagnostics,
            ctx,
        ));
    }

    let mut index_id_counter = 0;
    super::index_ids::assign_index_ids(&mut nodes, &mut index_id_counter);
    // Runs after the whole document is parsed, and after index ids are
    // assigned, because a substitution reference may be written before its
    // definition — nothing before this point could have resolved it yet.
    super::substitutions::resolve_substitutions(&mut nodes, &mut diagnostics);
    // After substitutions, so a refused role spliced in from a `replace`
    // definition is reported where it is used, like any other.
    super::refused_roles::report_refused_roles(&mut nodes, &mut diagnostics);
    // After substitutions, so every use of a definition holding a `:pep:` or
    // an `:index:` gets an anchor of its own; after refusals are lowered, so
    // an `:index:` whose entry was refused still gets one.
    super::index_ids::assign_inline_index_ids(&mut nodes, &mut index_id_counter);

    let include_sites = diagnostics.take_include_sites();
    let (entries, suppressions, source_files) = diagnostics.into_parts();
    let mut doc = Document::new(path.to_string(), nodes);
    doc.diagnostics = entries;
    doc.suppressions = suppressions;
    doc.metadata = metadata;
    doc.source_files = source_files;
    let mut source_map = syntax.into_source_map();
    source_map.include_sites = include_sites;
    // Last, on the finished document: it reads where each target was written,
    // which only the source map knows, and a target spliced in from an
    // `.. include::` clashes with the document's own.
    doc.diagnostics
        .extend(super::duplicate_targets::report_duplicate_targets(
            &doc.nodes,
            &source_map,
            &doc.source_files,
        ));
    DocumentParse {
        parsed: Parsed {
            document: doc,
            source_map,
        },
        roles: document_roles.in_force(),
    }
}
pub(crate) fn parse_blocks(
    lines: &[&str],
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut i = 0;
    // `.. noqa:` comments seen since the last block. They accumulate rather
    // than replace one another so that two written in a row both apply, and
    // they survive the blank-line skip below — a suppression is nearly always
    // separated from its block by one. Each keeps its line, which an editor
    // adds a further code to.
    let mut pending_noqa: Vec<(SuppressionCodes, Option<Span>)> = Vec::new();

    while i < lines.len() {
        let line = lines[i].trim_end();

        if line.trim().is_empty() {
            i += 1;
            continue;
        }

        // Read before the comment parser below, which consumes the line and
        // discards its text. A `.. noqa:` is still a comment and still renders
        // to nothing; only its payload is taken first.
        if let Some(noqa) = parse_noqa_comment(line) {
            for unknown in &noqa.unknown {
                diagnostics.push(Diagnostic::at(
                    DiagnosticCode::NoqaUnknownCode,
                    format!(
                        "'{unknown}' is not a diagnostic code, so this `.. noqa:` suppresses nothing"
                    ),
                    ctx.line_span(i, lines[i]),
                ));
            }
            pending_noqa.push((noqa.codes, ctx.line_span(i, line)));
        }

        // A comment is the one construct that does *not* consume the pending
        // suppressions: whatever sits between a `.. noqa:` and its block —
        // including a second `.. noqa:` — is not the thing being suppressed.
        if let Some((consumed, node)) = try_parse_comment(lines, i, ctx) {
            ctx.record_block(BlockKind::Comment, written_extent(lines, i, consumed, ctx));
            nodes.push(node);
            i += consumed;
            continue;
        }

        let (consumed, mut new_nodes) =
            try_parse_construct(lines, i, &nodes, adornment_order, diagnostics, ctx)
                .unwrap_or_else(|| parse_paragraph(lines, i, diagnostics, ctx));
        resolve_block_suppressions(&mut pending_noqa, diagnostics, ctx, i, consumed);
        record_block_syntax(&new_nodes, lines, i, consumed, ctx);
        record_block_lines(&mut new_nodes, lines, i, consumed, ctx);
        nodes.extend(new_nodes);
        i += consumed;
    }
    nodes
}

/// Tries every block construct in turn, in the order the RST grammar requires,
/// returning the lines consumed and the nodes produced.
///
/// Split out of [`parse_blocks`] so that the loop is about *bookkeeping* — the
/// blank-line skip, the pending `.. noqa:` comments, accumulating nodes — and
/// this is about *recognition*. Every arm did the same three things with its
/// result, and saying that once is what keeps a new construct to one line here.
///
/// Returns `None` when the line opens no construct, which the caller turns
/// into a paragraph.
fn try_parse_construct(
    lines: &[&str],
    i: usize,
    nodes: &[Node],
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Vec<Node>)> {
    let single = |(consumed, node): (usize, Node)| (consumed, vec![node]);

    // Indentation is checked first, ahead of every marker below, matching
    // docutils' own precedence: an indented directive, list or table nests
    // inside a block quote rather than being matched in place. Every other
    // branch here only ever sees a zero-indent line as a result.
    if let Some(found) = try_parse_block_quote(lines, i, adornment_order, diagnostics, ctx) {
        return Some(found);
    }
    if let Some(found) = try_parse_directive(lines, i, adornment_order, diagnostics, ctx) {
        return Some(found);
    }
    if let Some(found) = try_parse_target(lines, i, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_transition(lines, i, nodes, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_heading(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    // docutils' own relative order: `line_block` is tried immediately before
    // `grid_table_top`. A `|`-marker line can't collide with anything tried
    // earlier in this chain (directive/target/transition/heading markers are
    // all visually distinct), so it slots in here unmodified.
    if let Some(found) = try_parse_line_block(lines, i, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_grid_table(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_simple_table(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_bullet_list(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    // Before the definition list, which starts at any text above a
    // more-indented line: what an enumerator opens is only known to be text
    // once no enumerated list has been read from it, as in docutils.
    if let Some(found) = try_parse_enumerated_list(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_option_list(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_definition_list(lines, i, adornment_order, diagnostics, ctx) {
        return Some(single(found));
    }
    try_parse_doctest_block(lines, i).map(single)
}

/// Resolves every pending `.. noqa:` onto the block just parsed, which spans
/// `consumed` lines from `start`, and records the block as one a `.. noqa:`
/// written before it would cover.
///
/// This is where the scope rule lives: a suppression applies to the *next*
/// block, so it is only turned into a line range once that block's extent is
/// known. Because `parse_blocks` recurses, a `.. noqa:` written inside a
/// directive body or a list item resolves against that nested block, and one
/// written before a container covers everything nested in it. Both the
/// suppressions and the recorded site go through
/// [`SuppressionSite::suppression`], so a comment an editor writes where the
/// site says covers what the parser reads it as covering.
fn resolve_block_suppressions(
    pending: &mut Vec<(SuppressionCodes, Option<Span>)>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
    start: usize,
    consumed: usize,
) {
    // A block with no source position cannot be suppressed by line, so the
    // pending comments are dropped rather than pinned to an invented range.
    let Some(block) = ctx.lines_span(start, start + consumed.saturating_sub(1), "") else {
        pending.clear();
        return;
    };
    let comment = pending
        .iter()
        .rev()
        .find(|(codes, _)| matches!(codes, SuppressionCodes::Only(_)))
        .and_then(|(_, line)| *line);
    let site = SuppressionSite { block, comment };
    ctx.record_suppression_site(site);
    for (codes, _) in pending.drain(..) {
        diagnostics.suppress(site.suppression(codes));
    }
}

fn parse_paragraph(
    lines: &[&str],
    i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (usize, Vec<Node>) {
    let mut paragraph_text = String::new();
    // Built alongside the joined text, because this loop is the only place
    // both forms exist at once: once the lines are trimmed and joined, which
    // line a byte offset came from is no longer recoverable.
    let mut map = SourceMap::none();
    let mut current_pos_line = i;

    while current_pos_line < lines.len() {
        let line = lines[current_pos_line].trim_end();
        if line.trim().is_empty() {
            break;
        }

        if !paragraph_text.is_empty() {
            paragraph_text.push('\n');
        }
        let trimmed = line.trim();
        map.push(
            paragraph_text.len(),
            trimmed,
            current_pos_line,
            // The leading whitespace `trim` just removed, in characters.
            line.chars().take_while(|c| c.is_whitespace()).count(),
        );
        paragraph_text.push_str(trimmed);
        current_pos_line += 1;

        // A malformed target is a paragraph of its own: it holds the indented
        // lines a target would, not the block written directly below.
        if opens_target(lines[i])
            && lines
                .get(current_pos_line)
                .is_some_and(|next| !next.starts_with(' '))
        {
            break;
        }

        // Peek at next line to ensure we don't consume a heading's text line or overline
        if current_pos_line < lines.len() && detect_adornment(lines, current_pos_line).is_some() {
            break;
        }
    }

    if let Some(kept) = paragraph_before_literal_marker(&paragraph_text) {
        let lit_start = current_pos_line;
        let (lit_consumed, content) =
            collect_literal_block_body(lines, lit_start, diagnostics, ctx);
        let total_consumed = current_pos_line - i + lit_consumed;
        let literal_node = if let Some(content) = content {
            // Folded from the `::` line, as a directive is from its marker.
            let literal_lines = written_extent(lines, lit_start - 1, lit_consumed + 1, ctx);
            ctx.record_block(BlockKind::LiteralBlock, literal_lines);
            Some(Node::LiteralBlock {
                language: CodeLanguage::Inherit,
                content,
                block: ctx.record_block_lines(literal_lines),
            })
        } else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::LiteralBlockExpected,
                "Literal block expected; none found.",
                double_colon_span(lines[lit_start - 1], lit_start - 1, ctx),
            ));
            None
        };
        if kept.is_empty() {
            // A bare "::" is suppressed; emit only the literal block
            return (total_consumed, literal_node.into_iter().collect());
        }
        let inlines = parse_inline_text_mapped(kept, ctx.default_domain, &map, ctx);
        let paragraph = Node::Paragraph {
            content: inlines,
            block: ctx.record_block_lines(written_extent(lines, i, current_pos_line - i, ctx)),
        };
        let mut nodes = vec![paragraph];
        nodes.extend(literal_node);
        return (total_consumed, nodes);
    }

    let inlines = parse_inline_text_mapped(&paragraph_text, ctx.default_domain, &map, ctx);
    (current_pos_line - i, vec![Node::paragraph(inlines)])
}

/// The span of the `::` ending `line`, the `local_line`-th of the slice being
/// parsed: where a missing literal block is reported, since that is what the
/// author would change, and inside the paragraph a `.. noqa:` before it covers.
fn double_colon_span(line: &str, local_line: usize, ctx: &ParseCtx<'_>) -> Option<Span> {
    let end = line.trim_end().chars().count();
    let start = ctx.position(local_line, end.saturating_sub(2))?;
    Some(start.to(ctx.position(local_line, end)?))
}

/// The span of the `consumed` lines from `first`, up to the last one that is
/// not blank — where a block ends for an editor folding it — or `None` when
/// all of them are blank or the lines came from no source.
pub(crate) fn written_extent(
    lines: &[&str],
    first: usize,
    consumed: usize,
    ctx: &ParseCtx<'_>,
) -> Option<Span> {
    let end = (first + consumed).min(lines.len());
    let last = (first..end)
        .rev()
        .find(|at| !lines[*at].trim().is_empty())?;
    ctx.lines_span(first, last, lines[last].trim_end())
}

/// Records the `consumed` lines from `first` as where `nodes` was written,
/// when they are one node the construct that read it did not already place —
/// several nodes from one construct (a paragraph and the literal block its
/// `::` introduces, a splicing directive's) are placed by that construct.
fn record_block_lines(
    nodes: &mut [Node],
    lines: &[&str],
    first: usize,
    consumed: usize,
    ctx: &ParseCtx<'_>,
) {
    if let [node] = nodes
        && let Some(slot @ None) = node.block_mut()
    {
        *slot = ctx.record_block_lines(written_extent(lines, first, consumed, ctx));
    }
}

/// Records `nodes`, read from the `consumed` lines from `first`, as a block
/// an editor folds, when they are one table or doctest block.
fn record_block_syntax(
    nodes: &[Node],
    lines: &[&str],
    first: usize,
    consumed: usize,
    ctx: &ParseCtx<'_>,
) {
    let kind = match nodes {
        [Node::Table { .. }] => BlockKind::Table,
        [Node::DoctestBlock { .. }] => BlockKind::LiteralBlock,
        _ => return,
    };
    ctx.record_block(kind, written_extent(lines, first, consumed, ctx));
}

#[cfg(test)]
mod tests {

    use super::*;
    use rinx_ast::InlineNode;

    #[test]
    fn test_double_colon_span_covers_the_two_trailing_colons() {
        // Given — the second line of a slice, with trailing whitespace
        let ctx = ParseCtx::default();

        // When
        let span = double_colon_span("  text::  ", 1, &ctx).expect("a span");

        // Then — 1-based columns 7 and 8, ending after the second colon
        assert_eq!(span.start, rinx_ast::Position::new(2, 7));
        assert_eq!(span.end, rinx_ast::Position::new(2, 9));
    }

    /// The lines `nodes` were placed at by [`record_block_lines`], reading
    /// `lines` from the source, one row per placed node.
    fn placed_by_loop(nodes: &mut [Node], lines: &[&str]) -> Vec<Option<Span>> {
        let recorder = SyntaxRecorder::default();
        let base = ParseCtx::default();
        let ctx = base.with_syntax_recorder(&recorder);
        record_block_lines(nodes, lines, 0, lines.len(), &ctx);
        let map = recorder.into_source_map();
        nodes
            .iter()
            .map(|node| node.block().and_then(|id| map.block_lines(id)))
            .collect()
    }

    #[test]
    fn test_record_block_lines_places_one_unplaced_node_over_its_written_lines() {
        // Given
        let mut nodes = vec![Node::paragraph(Vec::new())];

        // When
        let placed = placed_by_loop(&mut nodes, &["One", "two.", ""]);

        // Then — up to its last written line
        assert_eq!(
            placed,
            [Some(Span::new(
                rinx_ast::Position::new(1, 1),
                rinx_ast::Position::new(2, 5)
            ))]
        );
    }

    #[test]
    fn test_record_block_lines_leaves_several_nodes_to_the_construct_that_read_them() {
        // Given
        let mut nodes = vec![Node::paragraph(Vec::new()), Node::paragraph(Vec::new())];

        // When
        let placed = placed_by_loop(&mut nodes, &["One", "two."]);

        // Then
        assert_eq!(placed, [None, None]);
    }

    #[test]
    fn test_record_block_lines_leaves_a_node_that_takes_no_lines() {
        // Given
        let mut nodes = vec![Node::Comment];

        // When
        let placed = placed_by_loop(&mut nodes, &[".. note"]);

        // Then
        assert_eq!(placed, [None]);
    }

    #[test]
    fn test_parse_blocks_empty_input() {
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();
        let nodes = parse_blocks(
            &[],
            &mut adornment_order,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert!(nodes.is_empty());
    }

    #[test]
    fn test_parse_blocks_simple_paragraph() {
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();
        let lines = vec!["Hello world"];
        let nodes = parse_blocks(
            &lines,
            &mut adornment_order,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            Node::Paragraph {
                content: inlines, ..
            } => {
                assert_eq!(inlines.len(), 1);
                assert_eq!(inlines[0], InlineNode::Text("Hello world".to_string()));
            }
            _ => panic!("Expected paragraph"),
        }
    }

    #[test]
    fn test_parse_blocks_maintains_adornment_order() {
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        let lines1 = vec!["Title 1", "======="];
        let nodes1 = parse_blocks(
            &lines1,
            &mut adornment_order,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert_eq!(nodes1.len(), 1);

        let lines2 = vec!["Title 2", "-------"];
        let nodes2 = parse_blocks(
            &lines2,
            &mut adornment_order,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert_eq!(nodes2.len(), 1);

        assert_eq!(adornment_order.len(), 2);
    }

    #[test]
    fn test_parse_blocks_collects_diagnostics() {
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        // This will trigger a diagnostic because of the unknown option
        let lines = vec![".. toctree::", "   :unknown_option: value"];
        let nodes = parse_blocks(
            &lines,
            &mut adornment_order,
            &mut diagnostics,
            &ParseCtx::default(),
        );

        assert_eq!(nodes.len(), 1);
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics[0]
                .message
                .contains("Invalid or non-standard Sphinx toctree option")
        );
    }

    // --- try_parse_comment unit tests ---
}
