//! Structural block-level node rendering: lists, tables, definition
//! lists, and the directive dispatcher — everything [`render_nodes`] reaches
//! while walking a document's node tree.

use rinx_ast::Named;
use rinx_ast::{Directive, InlineNode, Node, Toctree, ToctreeFlag};
use std::fmt::Write as _;

use super::admonitions::render_callout;
use super::block_quote::render_block_quote;
use super::contents::render_contents_directive;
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
use super::lists::render_list;
use super::math::render_math;
use super::page_sections::PageSections;
use super::source_line::{LineExtent, mark_source_lines};
use super::table_directive::{TableDirectiveParams, render_table_directive};
use super::target_anchor::{render_slug_anchor, render_target};
use super::uml::render_uml_directive;
use crate::RenderCtx;
use crate::class_attribute::class_attribute;
use crate::inline::render_inline;
use crate::link::draws_link;
use crate::nav::{expand_toctree_entries, write_nav_list};

/// Which of `node`'s lines its first tag names: a literal block's lines show
/// one to one, so a reader scrolls through it by line rather than across it.
fn line_extent(node: &Node) -> LineExtent {
    match node {
        Node::LiteralBlock { .. } | Node::DoctestBlock { .. } => LineExtent::StartAndEnd,
        _ => LineExtent::Start,
    }
}

/// Renders a sequence of inline nodes in order, sharing the same `ctx` across
/// calls. Used for both heading text and
/// paragraph content, which are both just a `Vec<InlineNode>`.
pub(super) fn render_inlines(html: &mut String, inlines: &[InlineNode], ctx: &mut RenderCtx<'_>) {
    for inline in inlines {
        render_inline(html, inline, ctx);
    }
}

/// Renders one paragraph, optionally carrying a class, with the markup `lead`
/// before its text and `trail` after it.
///
/// Only `.. dropdown::` asks for a class here; see
/// [`render_nodes_with_paragraph_class`].
fn render_paragraph(
    html: &mut String,
    inlines: &[InlineNode],
    class: Option<&str>,
    classes: &[String],
    (lead, trail): (&str, &str),
    ctx: &mut RenderCtx<'_>,
) {
    let classes = class.into_iter().chain(classes.iter().map(String::as_str));
    let _ = write!(html, "<p{}>{lead}", class_attribute(classes));
    render_inlines(html, inlines, ctx);
    let _ = writeln!(html, "{trail}</p>");
}

pub(crate) fn render_nodes(html: &mut String, nodes: &[Node], ctx: &mut RenderCtx<'_>) {
    render_nodes_with_paragraph_class(html, nodes, None, ctx);
}

/// [`render_nodes`], with `lead` (markup) at the start of the first paragraph
/// and `trail` at its end, or both in a paragraph of their own where `nodes` do
/// not start with one — how Sphinx places the label of a version change. Comments above the paragraph
/// are passed over, unlike in Sphinx: a `noqa` one must not change the page.
pub(super) fn render_nodes_with_lead(
    html: &mut String,
    nodes: &[Node],
    lead: &str,
    trail: &str,
    ctx: &mut RenderCtx<'_>,
) {
    let comments = nodes
        .iter()
        .take_while(|node| matches!(node, Node::Comment));
    let nodes = &nodes[comments.count()..];
    let Some((
        first @ Node::Paragraph {
            content, classes, ..
        },
        rest,
    )) = nodes.split_first()
    else {
        let _ = writeln!(html, "<p>{lead}{trail}</p>");
        render_nodes(html, nodes, ctx);
        return;
    };
    let from = html.len();
    render_paragraph(html, content, None, classes, (lead, trail), ctx);
    mark_source_lines(
        html,
        from,
        first.block(),
        line_extent(first),
        ctx.source_lines,
    );
    render_nodes(html, rest, ctx);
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
    let mut sections = PageSections::inside(&ctx.current_section);
    for node in nodes {
        let from = html.len();
        sections.pass(node, from, ctx);
        match node {
            Node::Heading {
                level,
                text,
                slug,
                classes,
                ..
            } => {
                render_slug_anchor(html, slug.as_ref(), ctx);
                // A document's first heading is its *title*, which the outline
                // unwraps — so its number is the document's own rather than a
                // section's.
                let id = ctx.anchors.section(node);
                let id = HeadingId {
                    id,
                    is_title: id.is_some() && id == ctx.title_section,
                };
                render_heading(html, *level, text, id, classes, ctx);
            }
            Node::Paragraph {
                content: inlines,
                classes,
                ..
            } => {
                render_paragraph(html, inlines, paragraph_class, classes, ("", ""), ctx);
            }
            Node::Target { .. } | Node::AnonymousTarget { .. } => {
                render_target(html, node, ctx);
            }
            Node::Comment | Node::SectionEnd { .. } => {}
            Node::Transition { .. } => {
                let _ = writeln!(html, "<hr />");
            }
            Node::RawHtml { html: raw, .. } => {
                crate::raw_markup::write_raw_html(html, raw, ctx);
                html.push('\n');
            }
            Node::Directive { directive, .. } => {
                render_directive(html, directive, ctx);
            }
            Node::BulletList { .. }
            | Node::EnumeratedList { .. }
            | Node::OptionList { .. }
            | Node::DefinitionList { .. } => render_list(html, node, ctx),
            Node::Table {
                header_rows,
                body_rows,
                classes,
                ..
            } => super::tables::render_table(html, header_rows, body_rows, classes, ctx),
            // A `::` block carries no options and names no language of its
            // own, but it is still highlighted — with whatever language the
            // enclosing `.. highlight::` set, exactly as Sphinx does.
            Node::LiteralBlock {
                language, content, ..
            } => {
                let resolved = language.resolve(&ctx.highlight_language);
                let layout =
                    super::code_block::CodeLayout::numbered_from(content, ctx.linenothreshold);
                super::code_block::render_code(
                    html,
                    content,
                    &resolved,
                    &layout,
                    ctx.highlight_force,
                    None,
                    ctx,
                );
            }
            // A bare `>>>` block. Rendered like the `.. doctest::` directive
            // form, which is what Sphinx does — and, unlike the literal block
            // above, this one is also executed.
            Node::DoctestBlock { content, .. } => {
                html.push_str(&render_bare_doctest_block(content, ctx));
            }
            Node::LineBlock { items, .. } => render_line_block(html, items, ctx),
            Node::BlockQuote {
                content,
                attribution,
                classes,
                ..
            } => {
                render_block_quote(html, content, attribution.as_deref(), classes, ctx);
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
}

/// What the page knows a heading by.
#[derive(Clone, Copy)]
struct HeadingId<'a> {
    /// The anchor of its section, unless it starts none.
    id: Option<&'a rinx_ast::SectionId>,
    /// Whether it is the title of the document.
    is_title: bool,
}

/// Renders one heading, with its section anchor and `:numbered:` number.
fn render_heading(
    html: &mut String,
    level: u8,
    text: &[InlineNode],
    HeadingId { id, is_title }: HeadingId<'_>,
    classes: &[String],
    ctx: &mut RenderCtx<'_>,
) {
    let tag = format!("h{}", level.clamp(1, 6));
    let class = class_attribute(classes.iter().map(String::as_str));
    let _ = write!(html, "<{tag}{class}");
    if let Some(id) = id {
        let escaped = html_escape::encode_double_quoted_attribute(id.as_str());
        let _ = write!(html, " id=\"{escaped}\"");
    }
    html.push('>');
    // A `.. contents::` covering this heading with `:backlinks:` other than
    // `none` wraps it in a link back to the table of contents — cloned out of
    // the map up front, since the map lives on `ctx` and every call below
    // needs `ctx` mutably too. `contents.rs`'s doc comment explains why this
    // is only ever populated *before* the heading renders. A title drawn with a
    // link of its own gets none, as in docutils, since HTML allows no `<a>`
    // in another. docutils overlooks what a role links; this does not.
    let mut title = String::new();
    let holds_link = draws_link(ctx, |ctx| render_inlines(&mut title, text, ctx));
    let backlink_href = id
        .and_then(|id| ctx.contents_backlinks.get(id))
        .filter(|_| !holds_link)
        .cloned();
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
        let from = html.len();
        let _ = write!(html, "<span class=\"section-number\">{number} </span>");
        ctx.leave_unsearched(&html[from..]);
    }
    html.push_str(&title);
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
    if let Some(id) = ctx.claim_target_id(toctree.options.name.as_ref().map(Named::value)) {
        let escaped = html_escape::encode_double_quoted_attribute(id);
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
    let from = html.len();
    write_nav_list(html, &entries, toctree.options.caption.as_deref());
    ctx.leave_unsearched(&html[from..]);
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

fn render_directive(html: &mut String, directive: &Directive, ctx: &mut RenderCtx<'_>) {
    // The `numfig` number of a captioned figure, table or code block; `None`
    // for every other directive.
    let number = ctx.numbering.caption_number(directive);
    match directive {
        Directive::Toctree(toctree) => render_toctree_directive(html, toctree, ctx),
        Directive::Contents(contents) => {
            render_contents_directive(html, contents, ctx);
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
            } else {
                crate::copied_content::report_unshown(&update.body, ctx);
            }
        }
        Directive::Grid(grid) => super::grid::render_grid(html, grid, ctx),
        Directive::GridItem(item) => super::grid::render_grid_item(html, item, ctx),
        Directive::Image(options) => render_image_directive(html, options, ctx),
        Directive::Figure(figure) => render_figure_directive(html, figure, number, ctx),
        directive @ (Directive::Admonition { .. }
        | Directive::VersionChange { .. }
        | Directive::SeeAlso { .. }) => render_callout(html, directive, ctx),
        Directive::Container { classes, body } => {
            super::container::render_container(html, classes, body, ctx);
        }
        Directive::Dropdown(dropdown) => {
            super::dropdown::render_dropdown(html, dropdown, ctx);
        }
        Directive::RstExample(example) => {
            super::rst_example::render_rst_example(html, example, number, ctx);
        }
        Directive::MarkupExample(example) => {
            super::markup_example::render_markup_example(html, example, number, ctx);
        }
        Directive::Rubric(rubric) => super::rubric::render_rubric(html, rubric, ctx),
        Directive::ButtonLink(button) => {
            super::button_link::render_button_link(html, button, ctx);
        }
        // Misplaced (see the variant's own doc); its body still renders.
        Directive::EntitySection { body, .. } => render_nodes(html, body, ctx),
        Directive::Glossary { entries, sorted } => render_glossary(html, entries, *sorted, ctx),
        Directive::Index { id, .. } => {
            if let Some(id) = ctx.index_anchor(id) {
                render_index_anchor(html, id);
            }
        }
        Directive::DomainObject { object: obj, .. } => render_domain_object(html, obj, ctx),
        Directive::Entity(entity) => super::entity::render_entity(html, entity, ctx),
        Directive::EntityTable(table) => {
            super::entity_table::render_entity_table(html, table, ctx);
        }
        Directive::Math { .. } => render_math(html, directive, ctx),
        Directive::DataTable { .. } => render_data_table_directive(html, directive, ctx),
        Directive::Table { .. } => render_wrapped_table_directive(html, directive, ctx),
        // A directive this build could not turn into content is the one
        // failure that must never be silent: it takes everything written
        // inside it off the page, so it is drawn as a visible error block
        // quoting its source.
        directive @ (Directive::Unknown { .. }
        | Directive::Malformed { .. }
        | Directive::RefusedSource { .. }) => {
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
}
