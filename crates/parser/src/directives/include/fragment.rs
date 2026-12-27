//! Parsing the text an include brings in, in its format, as a part of the page.

use std::borrow::Cow;

use rinx_ast::SourceFormat::{Markdown, Rst};
use rinx_ast::{IncludeSite, Node, Span};

use crate::blocks::{parse_blocks, section_end};
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::document_head::DocumentHead;
use crate::document_roles::with_own_default_role;
use crate::include_stack::IncludedPart;
use crate::markdown_inclusion::{MarkdownInclusion, RelativeDocs, relative_directory};
use crate::section_levels::SectionLevels;
use crate::tab_expansion::TabExpansion;
use crate::vertical_whitespace::vertical_whitespace_as_spaces;

use super::options::IncludeOptions;

/// The text an include brings in.
pub(super) struct Fragment<'t> {
    pub(super) part: IncludedPart,
    /// The part's text, and where its tabs stood.
    pub(super) text: TabExpansion<'t>,
    /// How many lines of the file are above it.
    pub(super) lines_above: usize,
    /// The line the directive opens on.
    pub(super) directive: Option<Span>,
}

/// Parses `fragment` as `options` say, `ctx` being that of the directive.
///
/// The text is parsed under a context that starts again at line 1 and stamps
/// the file onto every span it builds, so a diagnostic from inside the fragment
/// names the fragment. It is rebased on the line the part starts at, so a
/// position inside it is still a line of the file rather than of the part.
pub(super) fn parse_fragment(
    fragment: &Fragment<'_>,
    options: &IncludeOptions,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let (file, text) = (&fragment.part.file, &fragment.text);
    let file_id = diagnostics.intern_source_file(file);
    diagnostics.record_include_site(IncludeSite {
        directive: fragment.directive,
        file: file_id,
    });
    let mut stack = ctx.include_stack().to_vec();
    stack.push(fragment.part.clone());
    let format = options.format_in(ctx);
    // Metadata is that of the page only when all is reStructuredText. MyST-Parser
    // leaves out that of a Markdown file. docutils takes what a file of the other
    // format starts with for the page's when nothing stands above, and shows it
    // otherwise.
    let discarding = DocumentHead::discarding();
    let head = match (ctx.format(), format) {
        (Rst, Rst) => ctx.document_head(),
        _ => Some(&discarding),
    };
    let directory = directory_from_document(file, ctx);
    let file_ctx = ctx
        .included(file_id, file, &stack)
        .nested(fragment.lines_above, 0)
        .with_markdown_inclusion(markdown_inclusion(options, &directory, ctx))
        .with_document_head(head)
        .with_format(format);
    let file_ctx = file_ctx.with_tab_columns(&text.columns);
    // MyST-Parser reads Markdown as part of the page whatever it is told.
    let is_part = options.format.is_none() || (ctx.format(), format) == (Markdown, Markdown);
    let mut nodes = if is_part {
        parse_as_part(&text.text, section_levels, diagnostics, &file_ctx)
    } else {
        parse_as_document(&text.text, section_levels, diagnostics, &file_ctx)
    };
    // docutils has an element for the fields left out here, which a transition
    // may follow.
    if ctx.format() != format && discarding.has_fields() {
        nodes.insert(0, Node::Comment);
    }
    nodes
}

/// The blocks of `text`, an included file, as if they were written in the page.
///
/// `section_levels` is *not* reset: a section heading takes its level from the
/// document's own adornment sequence, which is what makes transclusion
/// transparent.
fn parse_as_part(
    text: &str,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let text = as_read(text, ctx);
    let lines: Vec<&str> = text.lines().collect();
    parse_blocks(&lines, section_levels, diagnostics, ctx)
}

/// `text` as the parser of the format in `ctx` reads it.
fn as_read<'t>(text: &'t str, ctx: &ParseCtx<'_>) -> Cow<'t, str> {
    match ctx.format() {
        Rst => vertical_whitespace_as_spaces(text),
        Markdown => Cow::Borrowed(text),
    }
}

/// The blocks of `text`, an included file read with a parser of its own.
///
/// docutils makes a document of it and takes over what is in that, below the
/// section the include stands in: neither the styles of its titles nor its link
/// definitions or its default role are those of the page. Its targets,
/// substitutions and roles are, as in any included file. What follows it on the
/// page goes on in the section the include stands in.
fn parse_as_document(
    text: &str,
    section_levels: &SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let mut inside = section_levels.of_other_document();
    let text = as_read(text, ctx);
    let lines: Vec<&str> = text.lines().collect();
    let mut read = || parse_blocks(&lines, &mut inside, diagnostics, ctx);
    let mut nodes = match ctx.format() {
        Rst => with_own_default_role(ctx.document_roles(), read),
        Markdown => match ctx.markdown_state() {
            Some(state) => state.with_own_definitions(read),
            None => read(),
        },
    };
    nodes.extend(section_end(&lines, section_levels, &inside, ctx));
    nodes
}

/// How the headings, images and links of a file fit the page, which Markdown
/// includes under `options` in `ctx`. `directory` is the file's, as the page
/// names it.
///
/// What an outer include says about paths goes on in the files that the file
/// includes, but not what it says about headings, as in MyST-Parser. The
/// directory is that of the innermost file with the option, seen from the page:
/// MyST-Parser takes it as seen from the file around.
fn markdown_inclusion<'a>(
    options: &'a IncludeOptions,
    directory: &'a str,
    ctx: &ParseCtx<'a>,
) -> MarkdownInclusion<'a> {
    if ctx.format() == Rst {
        return MarkdownInclusion::default();
    }
    let outer = ctx.markdown_inclusion();
    let docs = options
        .relative_docs
        .as_deref()
        .map(|prefix| RelativeDocs { prefix, directory });
    MarkdownInclusion {
        heading_offset: options.heading_offset,
        images: options
            .relative_images
            .then_some(directory)
            .or(outer.images),
        docs: docs.or(outer.docs),
    }
}

/// The directory of the file the loader calls `file`, as the document names it.
fn directory_from_document(file: &str, ctx: &ParseCtx<'_>) -> String {
    let document = ctx.document_id();
    let document = document.as_deref().map_or_else(
        || ctx.doc_path.to_string(),
        |document| ctx.project_path(document),
    );
    relative_directory(&document, &ctx.project_path(file))
}
