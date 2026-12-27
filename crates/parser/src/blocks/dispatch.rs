//! The block-level dispatch chain: the crate's `parse` entry points, the
//! `parse_blocks` loop each construct plugs into, ending at the paragraph
//! every line that matches nothing else lands in.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::try_parse_directive;
use crate::document_head::DocumentHead;
use crate::document_roles::{DocumentRoles, RolesInForce, with_own_default_role};
use crate::embedded_text::EmbeddedText;
use crate::headings::try_parse_heading;
use crate::indent::strip_common_indent;
use crate::myst::{MarkdownState, parse_markdown_blocks};
use crate::nesting::MAX_NESTING;
use crate::read_files::ReadFiles;
use crate::section_levels::SectionLevels;
use crate::syntax_recorder::SyntaxRecorder;
use crate::tab_expansion::{TabWidth, expand_tabs};
use crate::transitions::report_misplaced_transitions;
use crate::vertical_whitespace::vertical_whitespace_as_spaces;
use rinx_ast::{
    BlockKind, Diagnostic, DiagnosticCode, Directive, Document, Node, SourceFormat, Span,
};

use super::block_quote::try_parse_block_quote;
use super::bullet_list::try_parse_bullet_list;
use super::comment::try_parse_comment;
use super::definition_list::try_parse_definition_list;
use super::docinfo::read_document_metadata;
use super::doctest_block::try_parse_doctest_block;
use super::enumerated_list::try_parse_enumerated_list;
use super::explicit_markup::report_explicit_markup_end;
use super::indented_block::report_missing_blank_line;
use super::line_block::try_parse_line_block;
use super::option_list::try_parse_option_list;
use super::paragraph::parse_paragraph;
use super::pending_noqa::PendingNoqa;
use super::simple_table::try_parse_simple_table;
use super::splice::parse_spliced;
use super::table::try_parse_grid_table;
use super::target::try_parse_target;
use super::transition::try_parse_transition;
use crate::parser_config::MystConfig;

/// Parses a document into a [`Document`], beside the [`rinx_ast::SourceMap`] of
/// where its markup was written. The suffix of `path` says its format: `.md` is
/// `MyST` Markdown, anything else RST.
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
    let Node::Heading {
        level, text, block, ..
    } = node
    else {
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

/// A document's beginning, parsed: the document [`parse_prefix`] read, where
/// its markup was written, and what is in force where the text ends.
#[derive(Debug)]
pub struct PrefixParse {
    pub document: Document,
    pub source_map: rinx_ast::SourceMap,
    pub roles: RolesInForce,
    /// How a page in Markdown is read that has settings of its own in its front
    /// matter, or `None` for one read as its library says.
    pub page_myst: Option<MystConfig>,
}

/// What [`read_document`] read: the parse, and the roles in force at its
/// end, which only a prefix parse reports.
struct DocumentParse {
    parsed: Parsed,
    roles: RolesInForce,
    page_myst: Option<MystConfig>,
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
    let DocumentParse {
        parsed,
        roles,
        page_myst,
    } = read_document(path, input, ctx, Epilog::Left);
    PrefixParse {
        document: parsed.document,
        source_map: parsed.source_map,
        roles,
        page_myst,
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
    let input = crate::source_text(input);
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

    let document_ctx = ctx.for_document(path);
    let read_files = ReadFiles::default();
    let document_ctx = document_ctx.with_read_files(&read_files);
    // One table per document: Sphinx forgets a `.. role::` when the document
    // ends, and it applies only from its definition onwards, which the
    // sequential block parse below gives for free.
    let document_roles = DocumentRoles::default();
    let syntax = SyntaxRecorder::default();
    let roles_ctx = document_ctx.with_document_roles(&document_roles);
    let whole_ctx = roles_ctx.with_syntax_recorder(&syntax);
    let head = DocumentHead::default();
    let whole_ctx = whole_ctx.with_document_head(Some(&head));
    let markdown = MarkdownState::default();
    let whole_ctx = whole_ctx.with_markdown_state(&markdown);

    let mut nodes = match whole_ctx.format() {
        SourceFormat::Rst => read_rst(input, epilog, &mut diagnostics, &whole_ctx),
        SourceFormat::Markdown => read_markdown(input, &mut diagnostics, &whole_ctx),
    };

    let mut source_map = syntax.into_source_map();
    report_misplaced_transitions(&nodes, &head, &source_map, &mut diagnostics);

    let mut index_id_counter = 0;
    super::index_ids::assign_index_ids(&mut nodes, &mut index_id_counter);
    // Before the passes that recurse into inline content, this one included.
    crate::nesting::limit_inline_texts(&mut nodes, &mut diagnostics);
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
    doc.metadata = head.into_fields();
    if !ctx.parser_config().search {
        doc.leave_out_of_search();
    }
    doc.source_files = source_files;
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
        page_myst: markdown.into_page_config(),
    }
}

/// The blocks of `input`, a reStructuredText document, with those of the prolog
/// and epilog around them.
fn read_rst(
    input: &str,
    epilog: Epilog,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    // Every construct below measures columns in the expanded text, and the
    // context tells them back in the file's own characters.
    let expansion = expand_tabs(input, TabWidth::DEFAULT);
    let ctx = &ctx.with_tab_columns(&expansion.columns);
    let input = vertical_whitespace_as_spaces(&expansion.text);
    let all_lines: Vec<&str> = input.lines().collect();
    let mut section_levels = SectionLevels::default();

    let mut nodes = Vec::new();
    // Fields the document opens with are read ahead of the prolog, which
    // Sphinx inserts below them. Fields below a comment are read by
    // `parse_blocks`, as Sphinx inserts the prolog above the comment.
    let first = all_lines
        .iter()
        .take_while(|line| line.trim().is_empty())
        .count();
    let mut start = 0;
    if let Some((consumed, shown)) =
        try_parse_metadata(&all_lines, first, &mut section_levels, diagnostics, ctx)
    {
        PendingNoqa::default().resolve(first, consumed, diagnostics, ctx);
        nodes.extend(shown);
        start = first + consumed;
    }
    let ctx = &ctx.nested(start, 0);

    // `rst_prolog` and `rst_epilog`, each a segment of its own around the
    // document's lines, sharing its section levels and role table — see
    // `splice`.
    nodes.extend(parse_spliced(
        ctx.prolog(),
        &mut section_levels,
        diagnostics,
        ctx,
    ));
    nodes.extend(parse_blocks(
        &all_lines[start..],
        &mut section_levels,
        diagnostics,
        ctx,
    ));
    if epilog == Epilog::Appended {
        nodes.extend(parse_spliced(
            ctx.epilog(),
            &mut section_levels,
            diagnostics,
            ctx,
        ));
    }
    nodes
}

/// The blocks of `input`, reStructuredText written as `written` says in a
/// document of another format, of which `ctx` is the context there.
///
/// It is read as a document of its own whose titles lie below the section open
/// in `section_levels`, but has the roles, substitutions and targets of the
/// document around it, whose metadata it may start with. A default role it sets
/// ends with it, as docutils has one for each text.
pub(crate) fn parse_embedded_rst(
    input: &str,
    written: &EmbeddedText<'_>,
    section_levels: &SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let expansion = expand_tabs(input, TabWidth::DEFAULT);
    // An included file's metadata is no document's.
    let head = ctx.document_head().filter(|head| !head.is_discarding());
    let ctx = ctx.with_document_head(head);
    let ctx = ctx.embedded(SourceFormat::Rst, &expansion.columns, written);
    let input = vertical_whitespace_as_spaces(&expansion.text);
    let lines: Vec<&str> = input.lines().collect();
    let mut inside = section_levels.inside_open_section();
    let mut nodes = with_own_default_role(ctx.document_roles(), || {
        parse_blocks(&lines, &mut inside, diagnostics, &ctx)
    });
    nodes.extend(section_end(&lines, section_levels, &inside, &ctx));
    nodes
}

/// What ends the sections that `lines`, a document of its own inside another,
/// leave open. `around` are the levels of the section it is in, and `inside`
/// its own at its end.
pub(crate) fn section_end(
    lines: &[&str],
    around: &SectionLevels,
    inside: &SectionLevels,
    ctx: &ParseCtx<'_>,
) -> Option<Node> {
    let level = around.open_again_after(inside)?;
    let last = lines.iter().rposition(|line| !line.trim().is_empty())?;
    let line = ctx.line_span(last, lines[last].trim_end());
    ctx.record_block(BlockKind::SectionEnd { level }, line);
    Some(Node::SectionEnd {
        level,
        block: ctx.record_block_lines(line),
    })
}

/// The blocks of `input`, a Markdown document.
///
/// A tab in it is no spaces but a character, which code keeps. `rst_prolog` and
/// `rst_epilog` are not added: Sphinx's RST parser does that, which MyST-Parser
/// does not go through.
fn read_markdown(input: &str, diagnostics: &mut Diagnostics, ctx: &ParseCtx<'_>) -> Vec<Node> {
    let lines: Vec<&str> = input.lines().collect();
    parse_blocks(&lines, &mut SectionLevels::default(), diagnostics, ctx)
}

/// Parses `lines` as blocks, in document order.
///
/// Blocks nested deeper than [`crate::nesting::MAX_NESTING`] are reported and
/// quoted instead.
pub(crate) fn parse_blocks(
    lines: &[&str],
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    // Every nested block is read through here, so this one check bounds the
    // depth of the whole tree.
    let Some(ctx) = &ctx.one_level_deeper() else {
        return refuse_deep_blocks(lines, diagnostics, ctx);
    };
    if ctx.format() == SourceFormat::Markdown {
        return parse_markdown_blocks(lines, section_levels, diagnostics, ctx);
    }
    let mut nodes = Vec::new();
    let mut i = 0;
    let mut pending_noqa = PendingNoqa::default();

    while i < lines.len() {
        let line = lines[i].trim_end();

        if line.trim().is_empty() {
            i += 1;
            continue;
        }

        // Read before the comment parser below, which consumes the line and
        // discards its text. A `.. noqa:` is still a comment and still renders
        // to nothing; only its payload is taken first.
        pending_noqa.read(line, i, diagnostics, ctx);

        // A comment is the one construct that does *not* consume the pending
        // suppressions: whatever sits between a `.. noqa:` and its block —
        // including a second `.. noqa:` — is not the thing being suppressed.
        if let Some((consumed, node)) = try_parse_comment(lines, i, ctx) {
            ctx.record_block(BlockKind::Comment, written_extent(lines, i, consumed, ctx));
            nodes.push(node);
            // On the line below: a `.. noqa:` above a comment covers the next
            // block, not the comment.
            let end = i + consumed;
            report_explicit_markup_end(lines, i..end, end, diagnostics, ctx);
            i += consumed;
            continue;
        }

        let (consumed, mut new_nodes) =
            try_parse_metadata(lines, i, section_levels, diagnostics, ctx)
                .or_else(|| try_parse_construct(lines, i, &nodes, section_levels, diagnostics, ctx))
                .unwrap_or_else(|| parse_paragraph(lines, i, diagnostics, ctx));
        if let Some(head) = ctx.document_head() {
            head.pass(&new_nodes);
        }
        let end = i + consumed;
        report_explicit_markup_end(lines, i..end, end - 1, diagnostics, ctx);
        pending_noqa.resolve(i, consumed, diagnostics, ctx);
        record_block_syntax(&new_nodes, lines, i, consumed, ctx);
        record_block_lines(&mut new_nodes, lines, i, consumed, ctx);
        nodes.extend(new_nodes);
        i += consumed;
    }
    nodes
}

/// The error block quoting `lines`, whose blocks are nested too deeply to be
/// parsed; nothing when all of them are blank.
fn refuse_deep_blocks(
    lines: &[&str],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let is_written = |line: &&str| !line.trim().is_empty();
    let Some(first) = lines.iter().position(is_written) else {
        return Vec::new();
    };
    let source = strip_common_indent(&lines[first..]).trim_end().to_string();
    let written = written_extent(lines, first, lines.len() - first, ctx);
    vec![Node::Directive {
        directive: refuse_deep_source(source, ctx.line_span(first, lines[first]), diagnostics),
        block: ctx.record_block_lines(written),
    }]
}

/// The error block quoting `source`, blocks nested too deeply to be parsed,
/// reported at `first_line`.
pub(crate) fn refuse_deep_source(
    source: String,
    first_line: Option<Span>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let message = format!("blocks nested more than {MAX_NESTING} deep; shown as written");
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::BlockDepthExceeded,
        message.clone(),
        first_line,
    ));
    Directive::RefusedSource { source, message }
}

/// Reads the field list at line `i` as the document's metadata, when nothing
/// above it has ended the head of the document, returning the lines consumed
/// and the nodes of the fields that stay on the page.
///
/// Those are shown as any other field list is while none is supported.
fn try_parse_metadata(
    lines: &[&str],
    i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Vec<Node>)> {
    let head = ctx.document_head().filter(|head| head.is_open())?;
    let lines = &lines[i..];
    let metadata = read_document_metadata(lines);
    if metadata.end == 0 {
        return None;
    }
    head.end_with_fields(metadata.fields);

    let ctx = &ctx.nested(i, 0);
    report_missing_blank_line(
        DiagnosticCode::ListFieldNoBlankLine,
        "Field list",
        lines,
        metadata.end,
        diagnostics,
        ctx,
    );
    let mut shown = Vec::new();
    for field in metadata.displayed {
        shown.extend(parse_blocks(
            &lines[field.clone()],
            section_levels,
            diagnostics,
            &ctx.nested(field.start, 0),
        ));
    }
    Some((metadata.end, shown))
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
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Vec<Node>)> {
    let single = |(consumed, node): (usize, Node)| (consumed, vec![node]);

    // Indentation is checked first, ahead of every marker below, matching
    // docutils' own precedence: an indented directive, list or table nests
    // inside a block quote rather than being matched in place. Every other
    // branch here only ever sees a zero-indent line as a result.
    if let Some(found) = try_parse_block_quote(lines, i, section_levels, diagnostics, ctx) {
        return Some(found);
    }
    if let Some(found) = try_parse_directive(lines, i, section_levels, diagnostics, ctx) {
        return Some(found);
    }
    if let Some(found) = try_parse_target(lines, i, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_transition(lines, i, nodes, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_heading(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    // docutils' own relative order: `line_block` is tried immediately before
    // `grid_table_top`. A `|`-marker line can't collide with anything tried
    // earlier in this chain (directive/target/transition/heading markers are
    // all visually distinct), so it slots in here unmodified.
    if let Some(found) = try_parse_line_block(lines, i, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_grid_table(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_simple_table(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_bullet_list(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    // Before the definition list, which starts at any text above a
    // more-indented line: what an enumerator opens is only known to be text
    // once no enumerated list has been read from it, as in docutils.
    if let Some(found) = try_parse_enumerated_list(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_option_list(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    if let Some(found) = try_parse_definition_list(lines, i, section_levels, diagnostics, ctx) {
        return Some(single(found));
    }
    try_parse_doctest_block(lines, i).map(single)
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
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();
        let nodes = parse_blocks(
            &[],
            &mut section_levels,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert!(nodes.is_empty());
    }

    #[test]
    fn test_parse_blocks_simple_paragraph() {
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();
        let lines = vec!["Hello world"];
        let nodes = parse_blocks(
            &lines,
            &mut section_levels,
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
    fn test_parse_blocks_maintains_section_levels() {
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        let lines1 = vec!["Title 1", "======="];
        let nodes1 = parse_blocks(
            &lines1,
            &mut section_levels,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert_eq!(nodes1.len(), 1);

        let lines2 = vec!["Title 2", "-------"];
        let nodes2 = parse_blocks(
            &lines2,
            &mut section_levels,
            &mut diagnostics,
            &ParseCtx::default(),
        );
        assert_eq!(nodes2.len(), 1);

        assert!(matches!(nodes1[0], Node::Heading { level: 1, .. }));
        assert!(matches!(nodes2[0], Node::Heading { level: 2, .. }));
    }

    #[test]
    fn test_parse_blocks_collects_diagnostics() {
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // This will trigger a diagnostic because of the unknown option
        let lines = vec![".. toctree::", "   :unknown_option: value"];
        let nodes = parse_blocks(
            &lines,
            &mut section_levels,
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

    #[test]
    fn test_a_prefix_says_where_its_markup_is_and_how_the_page_is_read() {
        // Given
        let text = "---\nmyst:\n  substitutions:\n    a: b\n---\n\n{ref}`x`\n";

        // When
        let own = parse_prefix("a.md", text, &ParseCtx::default());
        let plain = parse_prefix("a.md", "text\n", &ParseCtx::default());

        // Then
        let names: Vec<&String> = own
            .page_myst
            .iter()
            .flat_map(|it| it.substitutions.keys())
            .collect();
        assert_eq!(names, ["a"]);
        assert_eq!(own.source_map.syntax.tokens.len(), 2);
        assert_eq!(plain.page_myst, None);
    }
}
