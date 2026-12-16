//! Structural block-level node rendering: lists, tables, definition
//! lists, and the directive dispatcher — everything [`render_nodes`] reaches
//! while walking a document's node tree.

use rinx_ast::Named;
use rinx_ast::{
    DefinitionListItem, Directive, Enumerator, InlineNode, LinkDestination, ListItem, Node,
    TableRow, Toctree, ToctreeFlag,
};
use std::fmt::Write as _;

use super::admonitions::{render_admonition, render_seealso, render_version_change};
use super::block_quote::render_block_quote;
use super::contents::{ContentsPlacement, render_contents_directive};
use super::data_table::{DataTableParams, render_data_table};
use super::directive_error::render_directive_error;
use super::doctest::{render_bare_doctest_block, render_doctest_block};
use super::domain_object::render_domain_object;
use super::entity_bar::render_entity_bar;
use super::entity_flow::render_entity_flow;
use super::entity_pie::render_entity_pie;
use super::entity_sequence::render_entity_sequence;
use super::figure::render_figure_directive;
use super::glossary::{render_glossary, render_index_anchor};
use super::image::render_image_directive;
use super::line_block::render_line_block;
use super::math::render_math;
use super::option_list::render_option_list;
use super::source_line::{LineExtent, mark_source_lines};
use super::table_directive::{TableDirectiveParams, render_table_directive};
use super::uml::render_uml_directive;
use crate::RenderCtx;
use crate::inline::render_inline;
use crate::nav::{expand_toctree_entries, write_nav_list};

/// Renders the `<li>` elements shared by both list kinds.
///
/// The two kinds differ only in their wrapper element — docutils models both
/// with one `list_item` node, and so does [`rinx_ast::ListItem`].
fn render_list_items(html: &mut String, items: &[ListItem], ctx: &mut RenderCtx) {
    for item in items {
        let from = html.len();
        let _ = write!(html, "<li>");
        render_nodes(html, &item.nodes, ctx);
        let _ = writeln!(html, "</li>");
        mark_source_lines(html, from, item.block, LineExtent::Start, ctx.source_lines);
    }
}

/// Renders a definition list, each item's `<dt>` naming its lines.
fn render_definition_list(html: &mut String, items: &[DefinitionListItem], ctx: &mut RenderCtx) {
    let _ = writeln!(html, "<dl>");
    for item in items {
        let from = html.len();
        let _ = write!(html, "<dt>");
        mark_source_lines(html, from, item.block, LineExtent::Start, ctx.source_lines);
        render_inlines(html, &item.term, ctx);
        let _ = writeln!(html, "</dt>");
        let _ = write!(html, "<dd>");
        render_nodes(html, &item.definition, ctx);
        let _ = writeln!(html, "</dd>");
    }
    let _ = writeln!(html, "</dl>");
}

/// Which of `node`'s lines its first tag names: a literal block's lines show
/// one to one, so a reader scrolls through it by line rather than across it.
fn line_extent(node: &Node) -> LineExtent {
    match node {
        Node::LiteralBlock { .. } | Node::DoctestBlock { .. } => LineExtent::StartAndEnd,
        _ => LineExtent::Start,
    }
}

/// Builds the opening `<ol>` tag for an enumerated list.
///
/// Sphinx emits only the sequence class here — its HTML writers carry a
/// literal `@@@ To do: prefix, suffix.` and drop the punctuation, so `(a)`,
/// `a)` and `a.` all render identically. rinx keeps the distinction:
/// the format class lets the stylesheet reproduce the parentheses the author
/// actually wrote. Do not "simplify" this back to Sphinx's output.
///
/// `start` is emitted only when the list does not begin at 1, matching
/// docutils. For the parenthesised formats the browser's own marker is
/// suppressed in CSS, so the starting point is additionally handed to the
/// counter as an inline `counter-reset`; the `start` attribute is still
/// present so the list numbers correctly without the stylesheet.
fn open_enumerated_list_tag(start: Enumerator) -> String {
    let mut tag = format!(
        "<ol class=\"{} {}\"",
        start.sequence().css_class(),
        start.format().css_class()
    );
    if start.ordinal() != 1 {
        let _ = write!(tag, " start=\"{}\"", start.ordinal());
    }
    if !start.format().is_native_marker() {
        let _ = write!(
            tag,
            " style=\"counter-reset: rsl {}\"",
            i64::from(start.ordinal()) - 1
        );
    }
    tag.push('>');
    tag
}

/// Collects the destinations of anonymous hyperlink targets, in document
/// order.
///
/// The match is deliberately exhaustive: every block-level container has to be
/// descended into, or an anonymous target written inside one silently fails to
/// pair with its reference. Leaving a `_` arm here is what let list, table and
/// definition-list bodies go unvisited for as long as they did.
pub(crate) fn collect_anonymous_targets(nodes: &[Node], targets: &mut Vec<LinkDestination>) {
    for node in nodes {
        match node {
            Node::AnonymousTarget { destination } => targets.push(destination.clone()),
            Node::Directive { directive, .. } => {
                collect_directive_anonymous_targets(directive, targets);
            }
            Node::BulletList { items, .. } | Node::EnumeratedList { items, .. } => {
                for item in items {
                    collect_anonymous_targets(&item.nodes, targets);
                }
            }
            Node::DefinitionList { items } => {
                for item in items {
                    collect_anonymous_targets(&item.definition, targets);
                }
            }
            Node::OptionList { items } => {
                for item in items {
                    collect_anonymous_targets(&item.description, targets);
                }
            }
            Node::Table {
                header_rows,
                body_rows,
                ..
            } => collect_row_anonymous_targets(header_rows.iter().chain(body_rows), targets),
            Node::BlockQuote { content, .. } => {
                collect_anonymous_targets(content, targets);
            }
            // The remaining node kinds have no block-level children at all. A
            // line block's content is `InlineNode` only, so it joins this
            // group too.
            Node::Heading { .. }
            | Node::Paragraph { .. }
            | Node::Target { .. }
            | Node::LiteralBlock { .. }
            | Node::DoctestBlock { .. }
            | Node::Comment
            | Node::Transition { .. }
            | Node::LineBlock { .. } => {}
        }
    }
}

/// What [`collect_anonymous_targets`] collects from the bodies `directive`
/// holds.
fn collect_directive_anonymous_targets(directive: &Directive, targets: &mut Vec<LinkDestination>) {
    match directive {
        Directive::Admonition { body, .. }
        | Directive::VersionChange { body, .. }
        | Directive::SeeAlso { body } => collect_anonymous_targets(body, targets),
        // The three sphinx-design containers, for the reason the doc comment
        // on `collect_anonymous_targets` gives: an anonymous target written
        // inside one would otherwise never pair with its reference.
        Directive::Dropdown(dropdown) => collect_anonymous_targets(&dropdown.body, targets),
        Directive::Grid(grid) => collect_anonymous_targets(&grid.body, targets),
        Directive::GridItem(item) => collect_anonymous_targets(&item.body, targets),
        Directive::DomainObject { object } => collect_anonymous_targets(object.body(), targets),
        Directive::Glossary { entries, .. } => {
            for entry in entries {
                collect_anonymous_targets(&entry.definition, targets);
            }
        }
        Directive::DataTable { rows, .. } => collect_row_anonymous_targets(rows, targets),
        // A `.. table::`-wrapped table has a bare one's header/body rows.
        Directive::Table {
            header_rows,
            body_rows,
            ..
        } => collect_row_anonymous_targets(header_rows.iter().chain(body_rows), targets),
        // Every other directive's payload is inline or verbatim.
        _ => {}
    }
}

/// What [`collect_anonymous_targets`] collects from the cells of `rows`.
fn collect_row_anonymous_targets<'a>(
    rows: impl IntoIterator<Item = &'a TableRow>,
    targets: &mut Vec<LinkDestination>,
) {
    for row in rows {
        for cell in &row.cells {
            collect_anonymous_targets(&cell.content, targets);
        }
    }
}

/// Renders a sequence of inline nodes in order, sharing the same `ctx`
/// (index/anon-target state) across calls. Used for both heading text and
/// paragraph content, which are both just a `Vec<InlineNode>`.
fn render_inlines(html: &mut String, inlines: &[InlineNode], ctx: &mut RenderCtx<'_>) {
    for inline in inlines {
        render_inline(html, inline, ctx);
    }
}

/// Renders one paragraph, optionally carrying a class.
///
/// Only `.. dropdown::` asks for a class here; see
/// [`render_nodes_with_paragraph_class`].
fn render_paragraph(
    html: &mut String,
    inlines: &[InlineNode],
    class: Option<&str>,
    ctx: &mut RenderCtx<'_>,
) {
    match class {
        Some(class) => {
            let class_attr = html_escape::encode_double_quoted_attribute(class);
            let _ = write!(html, "<p class=\"{class_attr}\">");
        }
        None => {
            let _ = write!(html, "<p>");
        }
    }
    render_inlines(html, inlines, ctx);
    let _ = writeln!(html, "</p>");
}

pub(crate) fn render_nodes(html: &mut String, nodes: &[Node], ctx: &mut RenderCtx<'_>) {
    render_nodes_with_paragraph_class(html, nodes, None, ctx);
}

/// [`render_nodes`], with a class stamped on the paragraphs of *this* list.
///
/// Exists for `.. dropdown::`, whose card body gives its own direct child
/// paragraphs `sd-card-text` and leaves paragraphs nested deeper alone
/// (sphinx-design's issue #40). Nested lists reach this through
/// [`render_nodes`] and therefore carry no class, which is exactly the
/// distinction being drawn — so this stays one traversal rather than the
/// caller rendering node by node, which would restart the section-index
/// bookkeeping below on every node.
pub(crate) fn render_nodes_with_paragraph_class(
    html: &mut String,
    nodes: &[Node],
    paragraph_class: Option<&str>,
    ctx: &mut RenderCtx<'_>,
) {
    // Only the document's own top level holds sections, so only there does a
    // heading carry an `id`. Clearing the flag for the duration of this list's
    // nested bodies — and restoring it after — keeps a heading inside an
    // admonition or a list item from claiming a section anchor that belongs to
    // the top-level heading at the same index.
    let at_top_level = std::mem::replace(&mut ctx.at_top_level, false);
    // A document's first heading is its *title*, which the outline unwraps —
    // so its number is the document's own rather than a section's.
    let title_index = nodes
        .iter()
        .position(|node| matches!(node, Node::Heading { .. }))
        .unwrap_or(usize::MAX);
    for (index, node) in nodes.iter().enumerate() {
        let from = html.len();
        match node {
            Node::Heading { level, text, .. } => {
                let id = at_top_level
                    .then(|| ctx.section_ids.get(&index))
                    .flatten()
                    .cloned();
                render_heading(html, *level, text, id.as_ref(), index == title_index, ctx);
            }
            Node::Paragraph {
                content: inlines, ..
            } => {
                render_paragraph(html, inlines, paragraph_class, ctx);
            }
            Node::Target {
                name, destination, ..
            } => {
                if destination.is_none()
                    && let Some(name) = ctx.claim_target_id(Some(name.value()))
                {
                    let escaped_name = html_escape::encode_text(name.as_str());
                    let _ = writeln!(html, "<a id=\"{escaped_name}\"></a>");
                }
            }
            // Anonymous targets and comments produce no HTML output.
            Node::AnonymousTarget { .. } | Node::Comment => {}
            Node::Transition { .. } => {
                let _ = writeln!(html, "<hr />");
            }
            Node::Directive { directive, .. } => {
                let placement = ContentsPlacement {
                    nodes,
                    index,
                    at_top_level,
                };
                render_directive(html, directive, placement, ctx);
            }
            Node::BulletList { items, .. } => {
                let _ = writeln!(html, "<ul>");
                render_list_items(html, items, ctx);
                let _ = writeln!(html, "</ul>");
            }
            Node::EnumeratedList { start, items } => {
                let _ = writeln!(html, "{}", open_enumerated_list_tag(*start));
                render_list_items(html, items, ctx);
                let _ = writeln!(html, "</ol>");
            }
            Node::OptionList { items } => {
                render_option_list(html, items, ctx);
            }
            Node::DefinitionList { items } => render_definition_list(html, items, ctx),
            Node::Table {
                header_rows,
                body_rows,
                ..
            } => super::tables::render_table(html, header_rows, body_rows, ctx),
            // A `::` block carries no options and names no language of its
            // own, but it is still highlighted — with whatever language the
            // enclosing `.. highlight::` set, exactly as Sphinx does.
            Node::LiteralBlock {
                language, content, ..
            } => {
                let resolved = language.resolve(&ctx.highlight_language);
                let force = ctx.highlight_force;
                super::code_block::render_code(
                    html,
                    content,
                    &resolved,
                    &super::code_block::CodeLayout::plain(),
                    force,
                    None,
                    ctx,
                );
            }
            // A bare `>>>` block. Rendered like the `.. doctest::` directive
            // form, which is what Sphinx does — and, unlike the literal block
            // above, this one is also executed.
            Node::DoctestBlock { content, .. } => {
                let rendered = render_bare_doctest_block(content, ctx);
                html.push_str(&rendered);
            }
            Node::LineBlock { items, .. } => render_line_block(html, items, ctx),
            Node::BlockQuote {
                content,
                attribution,
                ..
            } => {
                render_block_quote(html, content, attribution.as_deref(), ctx);
            }
        }
        mark_source_lines(
            html,
            from,
            node.block(),
            line_extent(node),
            ctx.source_lines,
        );
    }
    ctx.at_top_level = at_top_level;
}

/// Renders one heading, with its section anchor and `:numbered:` number.
fn render_heading(
    html: &mut String,
    level: u8,
    text: &[InlineNode],
    id: Option<&rinx_ast::SectionId>,
    is_title: bool,
    ctx: &mut RenderCtx<'_>,
) {
    let tag = format!("h{}", level.clamp(1, 6));
    match id {
        Some(id) => {
            let escaped = html_escape::encode_double_quoted_attribute(id.as_str());
            let _ = write!(html, "<{tag} id=\"{escaped}\">");
        }
        None => {
            let _ = write!(html, "<{tag}>");
        }
    }
    // A `.. contents::` covering this heading with `:backlinks:` other than
    // `none` wraps it in a link back to the table of contents — cloned out of
    // the map up front, since the map lives on `ctx` and every call below
    // needs `ctx` mutably too. `contents.rs`'s doc comment explains why this
    // is only ever populated *before* the heading renders.
    let backlink_href = id.and_then(|id| ctx.contents_backlinks.get(id)).cloned();
    if let Some(href) = &backlink_href {
        let escaped_href = html_escape::encode_double_quoted_attribute(href);
        let _ = write!(html, "<a class=\"toc-backref\" href=\"{escaped_href}\">");
    }
    // `:numbered:` shows the same number here as in the navigation, read from
    // the one map the analyzer wrote — computing it a second time is how a
    // toctree saying "2.1." could come to link at a heading rendered "3.4.".
    if let Some(id) = id
        && let Some(number) = heading_secnumber(ctx, id, is_title)
    {
        let _ = write!(html, "<span class=\"section-number\">{number} </span>");
    }
    render_inlines(html, text, ctx);
    if backlink_href.is_some() {
        html.push_str("</a>");
    }
    let _ = writeln!(html, "</{tag}>");
}

/// The number shown on one heading, already formatted with its document's
/// `:prefix:`/`:suffix:` — always empty for a `:numbered:` toctree, but set
/// when the document's own `.. sectnum::` assigned this number instead (see
/// `rinx_analyzer::section_numbering`).
///
/// A section's number is looked up by its id. The document's *title* heading
/// has no section number — the outline treats it as the document itself — so
/// it takes the document's own number instead. A `.. sectnum::`-numbered
/// document never sets that document number, so its title stays unnumbered,
/// matching plain docutils.
fn heading_secnumber(
    ctx: &RenderCtx<'_>,
    id: &rinx_ast::SectionId,
    is_title: bool,
) -> Option<String> {
    let numbers = ctx.index.section_numbers.get(ctx.original_doc_path)?;
    let raw = numbers
        .section(id)
        .or_else(|| is_title.then(|| numbers.document()).flatten())?;
    Some(format!(
        "{}{}{}",
        numbers.prefix(),
        crate::nav::format_secnumber(raw),
        numbers.suffix()
    ))
}

/// Renders a `.. toctree::` in a page's body.
///
/// The entries come from *this directive*, not from a flattened tree looked up
/// by document — which is what makes two toctrees in one document, with
/// different options, finally render differently. The sidebar walks the same
/// graph separately, through `page::layout`.
fn render_toctree_directive(html: &mut String, toctree: &Toctree, ctx: &mut RenderCtx<'_>) {
    // `:name:` makes the toctree a `:ref:` target, so its anchor is emitted
    // even for a `:hidden:` toctree — which otherwise renders nothing, and
    // would leave every reference to it dangling.
    if let Some(name) = ctx.claim_target_id(toctree.options.name.as_ref().map(Named::value)) {
        let escaped = html_escape::encode_double_quoted_attribute(name.as_str());
        let _ = writeln!(html, "<a id=\"{escaped}\"></a>");
    }

    if toctree.options.has(ToctreeFlag::Hidden) {
        return;
    }

    let entries = expand_toctree_entries(
        toctree,
        ctx.original_doc_path,
        ctx.index,
        ctx.doc_path,
        ctx.original_doc_path,
    );
    write_nav_list(html, &entries, toctree.options.caption.as_deref());
}

/// Renders a `.. table::`.
///
/// Split out of [`render_directive`] for [`render_data_table_directive`]'s
/// reason: its options destructured inline made that match too long to read.
fn render_wrapped_table_directive(
    html: &mut String,
    directive: &Directive,
    ctx: &mut RenderCtx<'_>,
) {
    let Directive::Table {
        title,
        widths,
        width,
        align,
        classes,
        name,
        header_rows,
        body_rows,
        ..
    } = directive
    else {
        return;
    };
    render_table_directive(
        html,
        TableDirectiveParams {
            title: title.as_deref(),
            widths: widths.as_ref(),
            width: width.as_deref(),
            align: *align,
            classes,
            name: name.as_ref().map(Named::value),
            number: ctx.numbering.caption_number(directive),
            header_rows,
            body_rows,
        },
        ctx,
    );
}

/// Renders a `.. list-table::`/`.. csv-table::`.
///
/// Split out of [`render_directive`] because destructuring its ten options
/// inline made that match too long to read; nothing else distinguishes it.
fn render_data_table_directive(html: &mut String, directive: &Directive, ctx: &mut RenderCtx<'_>) {
    let Directive::DataTable {
        source,
        title,
        header_rows,
        stub_columns,
        widths,
        width,
        align,
        classes,
        name,
        rows,
        ..
    } = directive
    else {
        return;
    };
    render_data_table(
        html,
        DataTableParams {
            source: *source,
            title: title.as_deref(),
            header_rows: *header_rows,
            stub_columns: *stub_columns,
            widths: widths.as_ref(),
            width: width.as_deref(),
            align: *align,
            classes,
            name: name.as_ref().map(Named::value),
            number: ctx.numbering.caption_number(directive),
            rows,
        },
        ctx,
    );
}

fn render_directive(
    html: &mut String,
    directive: &Directive,
    placement: ContentsPlacement<'_>,
    ctx: &mut RenderCtx<'_>,
) {
    // The `numfig` number of a captioned figure, table or code block; `None`
    // for every other directive.
    let number = ctx.numbering.caption_number(directive);
    match directive {
        Directive::Toctree(toctree) => render_toctree_directive(html, toctree, ctx),
        Directive::Contents(contents) => {
            render_contents_directive(html, contents, placement, ctx);
        }
        Directive::CodeBlock(block) => {
            super::code_block::render_code_block_directive(html, block, number, ctx);
        }
        Directive::Highlight {
            language,
            linenothreshold,
            force,
        } => super::code_block::apply_highlight_directive(language, *linenothreshold, *force, ctx),
        Directive::Uml(uml) => render_uml_directive(html, uml, ctx),
        // A generated picture rather than a written one, but a picture all the
        // same: the markup below it is the diagrams' own.
        Directive::EntityFlow(flow) => render_entity_flow(html, flow, ctx),
        Directive::EntitySequence(sequence) => render_entity_sequence(html, sequence, ctx),
        Directive::EntityPie(pie) => render_entity_pie(html, pie, ctx),
        Directive::EntityBar(bar) => render_entity_bar(html, bar, ctx),
        Directive::EntityUpdate(update) => {
            if ctx.show_entity_updates.is_visible() {
                super::entity_update::render_entity_update(html, update, ctx);
            }
        }
        Directive::Grid(grid) => super::grid::render_grid(html, grid, ctx),
        Directive::GridItem(item) => super::grid::render_grid_item(html, item, ctx),
        Directive::Image(options) => render_image_directive(html, options, ctx),
        Directive::Figure(figure) => render_figure_directive(html, figure, number, ctx),
        Directive::Admonition {
            kind,
            title,
            collapsible,
            body,
        } => render_admonition(html, *kind, title.as_deref(), *collapsible, body, ctx),
        Directive::VersionChange {
            kind,
            version,
            body,
        } => render_version_change(html, *kind, version, body, ctx),
        Directive::SeeAlso { body } => render_seealso(html, body, ctx),
        Directive::Dropdown(dropdown) => {
            super::dropdown::render_dropdown(html, dropdown, ctx);
        }
        Directive::ButtonLink(button) => {
            super::button_link::render_button_link(html, button, ctx);
        }
        // Misplaced (see the variant's own doc); its body still renders.
        Directive::EntitySection { body, .. } => render_nodes(html, body, ctx),
        Directive::Glossary { entries, .. } => render_glossary(html, entries, ctx),
        Directive::Index { id, .. } => render_index_anchor(html, id),
        Directive::DomainObject { object: obj, .. } => render_domain_object(html, obj, ctx),
        Directive::Entity(entity) => super::entity::render_entity(html, entity, ctx),
        Directive::EntityTable(table) => {
            super::entity_table::render_entity_table(html, table, ctx);
        }
        Directive::Math {
            parts,
            label,
            nowrap,
            classes,
            span,
        } => render_math(
            html,
            parts,
            label.as_ref().map(Named::value),
            *nowrap,
            classes,
            *span,
            ctx,
        ),
        Directive::DataTable { .. } => render_data_table_directive(html, directive, ctx),
        Directive::Table { .. } => render_wrapped_table_directive(html, directive, ctx),
        // A directive this build could not turn into content is the one
        // failure that must never be silent: it takes everything written
        // inside it off the page, so it is drawn as a visible error block
        // quoting its source.
        directive @ (Directive::Unknown { .. } | Directive::Malformed { .. }) => {
            render_directive_error(html, directive);
        }
        directive @ (Directive::PyCurrentModule { .. }
        | Directive::CNamespace { .. }
        | Directive::CNamespacePush { .. }
        | Directive::CNamespacePop
        | Directive::StdProgram { .. }
        | Directive::DocTest(_)
        | Directive::Sectnum(_)
        | Directive::SubstitutionDefinition(_)) => {
            render_side_effect_directive(html, directive, ctx);
        }
    }
}

/// The directives with no content-shaped output of their own: they either
/// execute outside the render pass entirely, or were already fully handled
/// elsewhere. Split out of [`render_directive`]
/// once this last group of arms pushed it past its line limit — every variant
/// it's called with is named explicitly in the arm above, so the `unreachable!`
/// below only fires if that arm's list and this match ever drift apart.
fn render_side_effect_directive(html: &mut String, directive: &Directive, ctx: &mut RenderCtx<'_>) {
    match directive {
        // Presentation only — whether this block's code passes, fails, or is
        // never run is decided by a separate, opt-in test target, and cannot
        // influence the HTML.
        Directive::DocTest(block) => {
            if let Some(rendered) = render_doctest_block(block, ctx) {
                html.push_str(&rendered);
            }
        }
        // `SubstitutionDefinition` was already spliced in by the parser's
        // `resolve_substitutions` pass, `Sectnum`'s numbers are precomputed,
        // and the scope a scope-moving directive sets was applied for the
        // whole document by `rinx_scope::DocumentScopes`, so none of them
        // produces output here.
        Directive::Sectnum(_)
        | Directive::SubstitutionDefinition(_)
        | Directive::PyCurrentModule { .. }
        | Directive::CNamespace { .. }
        | Directive::CNamespacePush { .. }
        | Directive::CNamespacePop
        | Directive::StdProgram { .. } => {}
        _ => unreachable!("render_directive routes every other variant to its own arm"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render;
    use rinx_ast::TargetSearchOrder;
    use rinx_ast::{Document, EnumeratorFormat, EnumeratorSequence};
    use rinx_index::ProjectIndex;

    /// Builds a two-item enumerated list starting at `ordinal`.
    fn enumerated_list(
        sequence: EnumeratorSequence,
        format: EnumeratorFormat,
        ordinal: u32,
    ) -> Node {
        Node::EnumeratedList {
            start: Enumerator::new(sequence, format, ordinal).expect("valid ordinal"),
            items: vec![
                ListItem {
                    nodes: vec![Node::paragraph(vec![InlineNode::Text("One".to_string())])],
                    block: None,
                },
                ListItem {
                    nodes: vec![Node::paragraph(vec![InlineNode::Text("Two".to_string())])],
                    block: None,
                },
            ],
        }
    }

    #[test]
    fn test_render_bullet_list() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![
                    rinx_ast::ListItem {
                        nodes: vec![Node::paragraph(vec![InlineNode::Text(
                            "Item 1".to_string(),
                        )])],
                        block: None,
                    },
                    rinx_ast::ListItem {
                        nodes: vec![Node::paragraph(vec![InlineNode::Text(
                            "Item 2".to_string(),
                        )])],
                        block: None,
                    },
                ],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<ul>\n<li><p>Item 1</p>\n</li>\n<li><p>Item 2</p>\n</li>\n</ul>\n"
        );
    }
    #[test]
    fn test_render_bullet_list_nested() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![rinx_ast::ListItem {
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Parent".to_string())]),
                        Node::BulletList {
                            bullet: '-',
                            items: vec![rinx_ast::ListItem {
                                nodes: vec![Node::paragraph(vec![InlineNode::Text(
                                    "Child".to_string(),
                                )])],
                                block: None,
                            }],
                        },
                    ],
                    block: None,
                }],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains(
            "<ul>\n<li><p>Parent</p>\n<ul>\n<li><p>Child</p>\n</li>\n</ul>\n</li>\n</ul>"
        ));
    }
    #[test]
    fn test_render_bullet_list_multi_paragraph() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![rinx_ast::ListItem {
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Para 1".to_string())]),
                        Node::paragraph(vec![InlineNode::Text("Para 2".to_string())]),
                    ],
                    block: None,
                }],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("<li><p>Para 1</p>\n<p>Para 2</p>\n</li>"));
    }
    #[test]
    fn test_render_enumerated_list() {
        // Given a plain arabic list starting at one
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                1,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then it becomes an `<ol>` carrying its sequence and format classes,
        // with no `start` attribute and no counter styling
        assert_eq!(
            result,
            "<ol class=\"arabic period\">\n<li><p>One</p>\n</li>\n<li><p>Two</p>\n</li>\n</ol>\n"
        );
    }
    #[test]
    fn test_render_enumerated_list_carries_each_sequence_class() {
        // Given each enumeration sequence
        let expected = [
            (EnumeratorSequence::Arabic, "arabic"),
            (EnumeratorSequence::LowerAlpha, "loweralpha"),
            (EnumeratorSequence::UpperAlpha, "upperalpha"),
            (EnumeratorSequence::LowerRoman, "lowerroman"),
            (EnumeratorSequence::UpperRoman, "upperroman"),
        ];
        let index = ProjectIndex::default();

        for (sequence, class) in expected {
            let doc = Document::new(
                "test.rst".to_string(),
                vec![enumerated_list(sequence, EnumeratorFormat::Period, 1)],
            );

            // When rendering it
            let result = render(&doc, &index, &doc.path).html;

            // Then the class names the sequence, matching Sphinx's vocabulary
            assert!(
                result.starts_with(&format!("<ol class=\"{class} period\">")),
                "{sequence:?}: {result}"
            );
        }
    }
    #[test]
    fn test_render_enumerated_list_distinguishes_the_punctuation_formats() {
        // Given the same list in each format
        let expected = [
            (EnumeratorFormat::Period, "period"),
            (EnumeratorFormat::RightParen, "rparen"),
            (EnumeratorFormat::Parens, "parens"),
        ];
        let index = ProjectIndex::default();

        for (format, class) in expected {
            let doc = Document::new(
                "test.rst".to_string(),
                vec![enumerated_list(EnumeratorSequence::Arabic, format, 1)],
            );

            // When rendering it
            let result = render(&doc, &index, &doc.path).html;

            // Then the format reaches the HTML. Sphinx drops it, so `(1)` and
            // `1.` are indistinguishable in its output; keeping the class is
            // what lets the stylesheet reproduce the author's punctuation.
            assert!(
                result.contains(&format!("class=\"arabic {class}\"")),
                "{format:?}: {result}"
            );
        }
    }
    #[test]
    fn test_render_enumerated_list_emits_a_start_attribute_only_when_it_is_not_one() {
        // Given lists starting at one and at five
        let index = ProjectIndex::default();
        let from_one = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                1,
            )],
        );
        let from_five = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                5,
            )],
        );

        // When rendering both
        let default_start = render(&from_one, &index, &from_one.path).html;
        let shifted_start = render(&from_five, &index, &from_five.path).html;

        // Then only the shifted list carries the attribute
        assert!(!default_start.contains("start="), "{default_start}");
        assert!(shifted_start.contains("start=\"5\""), "{shifted_start}");
    }
    #[test]
    fn test_render_enumerated_list_seeds_the_counter_for_parenthesised_formats() {
        // Given a parenthesised list starting at five
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::LowerAlpha,
                EnumeratorFormat::Parens,
                5,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the CSS counter is seeded one below the start, since the
        // stylesheet suppresses the browser's own marker for this format
        assert!(
            result.contains("style=\"counter-reset: rsl 4\""),
            "{result}"
        );
    }
    #[test]
    fn test_render_enumerated_list_does_not_seed_a_counter_for_the_period_format() {
        // Given a period-format list starting at five
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                5,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then no counter styling is emitted — the browser's own marker already
        // renders this format, and `start` alone positions it
        assert!(!result.contains("counter-reset"), "{result}");
    }
    #[test]
    fn test_render_enumerated_list_seeds_a_negative_counter_for_a_zero_start() {
        // Given a list starting at zero, which docutils accepts from `0.`
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::RightParen,
                0,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the counter is seeded below zero rather than clamped, so the
        // first item still shows `0)`
        assert!(
            result.contains("style=\"counter-reset: rsl -1\""),
            "{result}"
        );
    }
    #[test]
    fn test_render_enumerated_list_nested() {
        // Given an enumerated list whose first item contains another
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::EnumeratedList {
                start: Enumerator::new(EnumeratorSequence::Arabic, EnumeratorFormat::Period, 1)
                    .unwrap(),
                items: vec![ListItem {
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Parent".to_string())]),
                        enumerated_list(
                            EnumeratorSequence::LowerAlpha,
                            EnumeratorFormat::Parens,
                            1,
                        ),
                    ],
                    block: None,
                }],
            }],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the inner list nests inside the outer item
        assert!(
            result.contains("<li><p>Parent</p>\n<ol class=\"loweralpha parens\""),
            "{result}"
        );
        assert!(result.contains("</ol>\n</li>\n</ol>\n"), "{result}");
    }
    #[test]
    fn test_line_extent_names_a_literal_blocks_last_line_and_a_paragraphs_first_only() {
        // Given
        let literal = Node::LiteralBlock {
            language: rinx_ast::CodeLanguage::Inherit,
            content: "code".to_string(),
            block: None,
        };
        let doctest = Node::DoctestBlock {
            content: rinx_ast::HashedContent::new(">>> 1".to_string()),
            block: None,
        };
        let paragraph = Node::paragraph(Vec::new());

        // When
        let extents = [&literal, &doctest, &paragraph].map(line_extent);

        // Then
        assert_eq!(
            extents,
            [
                LineExtent::StartAndEnd,
                LineExtent::StartAndEnd,
                LineExtent::Start
            ]
        );
    }

    #[test]
    fn test_render_definition_list() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::DefinitionList {
                items: vec![
                    rinx_ast::DefinitionListItem {
                        term: vec![InlineNode::Text("Term 1".to_string())],
                        definition: vec![Node::paragraph(vec![InlineNode::Text(
                            "Def 1".to_string(),
                        )])],
                        block: None,
                    },
                    rinx_ast::DefinitionListItem {
                        term: vec![InlineNode::Text("Term 2".to_string())],
                        definition: vec![Node::paragraph(vec![InlineNode::Text(
                            "Def 2".to_string(),
                        )])],
                        block: None,
                    },
                ],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<dl>\n<dt>Term 1</dt>\n<dd><p>Def 1</p>\n</dd>\n<dt>Term 2</dt>\n<dd><p>Def 2</p>\n</dd>\n</dl>\n"
        );
    }
    #[test]
    fn test_render_definition_list_escapes_and_renders_inline_markup_in_term() {
        // Given a term containing a domain-object reference, mirroring the
        // CPython benchmark's `seealso` definition-list content
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::DefinitionList {
                items: vec![rinx_ast::DefinitionListItem {
                    term: vec![
                        InlineNode::Text("Module ".to_string()),
                        InlineNode::DomainObjectReference {
                            object_type: rinx_ast::ObjectType::Py(rinx_ast::PyObjectType::Module),
                            name: "curses.ascii".to_string(),
                            display: "curses.ascii".to_string(),
                            link: true,
                            search_order: TargetSearchOrder::LeastQualifiedFirst,
                            span: None,
                            inventory: rinx_ast::InventorySelector::Any,
                        },
                    ],
                    definition: vec![Node::paragraph(vec![InlineNode::Text(
                        "Utilities for ASCII characters.".to_string(),
                    )])],
                    block: None,
                }],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then the <dt> contains the rendered inline markup, not raw text
        assert!(result.starts_with("<dl>\n<dt>Module "));
        assert!(result.contains("curses.ascii"));
        assert!(result.contains("<dd><p>Utilities for ASCII characters.</p>\n</dd>"));
    }

    /// An anonymous target to `uri`.
    fn anonymous(uri: &str) -> Node {
        Node::AnonymousTarget {
            destination: LinkDestination::Uri(uri.to_string()),
        }
    }

    /// A row of one cell holding `content`.
    fn row_of(content: Vec<Node>) -> TableRow {
        TableRow {
            cells: vec![rinx_ast::TableCell {
                colspan: 1,
                rowspan: 1,
                content,
            }],
        }
    }

    #[test]
    fn test_collect_directive_anonymous_targets_reads_a_container_body() {
        // Given
        let directive = Directive::SeeAlso {
            body: vec![anonymous("https://a.example")],
        };
        let mut targets = Vec::new();

        // When
        collect_directive_anonymous_targets(&directive, &mut targets);

        // Then
        assert_eq!(
            targets,
            vec![LinkDestination::Uri("https://a.example".to_string())]
        );
    }

    #[test]
    fn test_collect_directive_anonymous_targets_ignores_a_directive_without_a_body() {
        // Given
        let directive = Directive::CNamespace { namespace: None };
        let mut targets = Vec::new();

        // When
        collect_directive_anonymous_targets(&directive, &mut targets);

        // Then
        assert!(targets.is_empty());
    }

    #[test]
    fn test_collect_row_anonymous_targets_reads_every_cell_in_order() {
        // Given
        let rows = [
            row_of(vec![anonymous("first")]),
            row_of(vec![anonymous("second")]),
        ];
        let mut targets = Vec::new();

        // When
        collect_row_anonymous_targets(&rows, &mut targets);

        // Then
        assert_eq!(
            targets,
            vec![
                LinkDestination::Uri("first".to_string()),
                LinkDestination::Uri("second".to_string()),
            ]
        );
    }
}
