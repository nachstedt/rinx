//! The completion a request asks for in a document in Markdown.
//!
//! What stands at the cursor is asked of the parser, as
//! [`crate::completion`]'s `markdown` says: each line that finishes what is typed
//! is parsed with the text around it, until one is read as it was meant.

use std::sync::Arc;

use lsp_types::{CompletionItem, Uri};
use rinx_ast::{
    BlockKind, InlineNode, MarkdownLink, Position, SourceFormat, resolve_from_document,
};
use rinx_parser::{MystConfig, PrefixParse, front_matter_lines};

use super::completions::NameableFiles;
use super::projects::ProjectId;
use super::state::ServerState;
use crate::completion::{
    Destination, DestinationContext, DirectiveContext, DirectiveVocabulary, FenceRest, Opened,
    ProbeEnd, ProbedLink, RoleContext, RoleNameContext, RoleVocabulary, TextFormat,
    directive_items, file_items, front_matter_at, front_matter_items, is_fence_closed,
    is_readable_name, is_scoped, language_items, line_without_closers, longer_fences_around,
    longest_backtick_run, markdown_role_insertion, noqa_code_at, noqa_code_items, openings,
    option_line, probe_text, probed_link, role_name_items, scheme_items, substitution_items,
    written_destination,
};
use crate::diagnostics::parse_prefix;
use crate::position::{char_index_of, line_range};
use crate::reference_at::reference_at;

/// Completion items, and whether the client is to ask again as more is typed.
type Items = (Vec<CompletionItem>, bool);

/// The line being completed.
struct Place<'t> {
    uri: &'t Uri,
    project: ProjectId,
    doc_path: &'t str,
    lines: &'t [&'t str],
    /// Its index, from 0.
    line: usize,
    cursor: usize,
    /// The range of the characters given.
    range: &'t dyn Fn(&std::ops::Range<usize>) -> lsp_types::Range,
}

impl ServerState {
    /// The items completing what stands at `position` of `uri`, the document
    /// `doc_path` of `project`, and whether they are incomplete. `trigger` is the
    /// character whose typing asked, if one did.
    pub(super) fn complete_markdown(
        &mut self,
        uri: &Uri,
        project: ProjectId,
        doc_path: &str,
        position: lsp_types::Position,
        trigger: Option<&str>,
    ) -> Option<Items> {
        let text = self.documents.get(uri)?.text.clone();
        let lines: Vec<&str> = text.lines().collect();
        let line = position.line as usize;
        let written = *lines.get(line)?;
        let cursor = char_index_of(written, position.character, self.encoding);
        let encoding = self.encoding;
        let place = Place {
            uri,
            project,
            doc_path,
            lines: &lines,
            line,
            cursor,
            range: &|characters| line_range(written, position.line, characters.clone(), encoding),
        };
        if let Some(within) = front_matter_lines(&text)
            && line < within.end
        {
            let context = within
                .contains(&line)
                .then(|| front_matter_at(&lines, &within, line, cursor))??;
            return Some((
                front_matter_items(&context, (place.range)(&context.replace)),
                false,
            ));
        }
        if let Some(context) = noqa_code_at(written, cursor, SourceFormat::Markdown) {
            let number = position.line + 1;
            let parsed = self.probe(&place, &text, written, ProbeEnd::Line)?;
            let is_comment = parsed.source_map.syntax.blocks.iter().any(|block| {
                block.kind == BlockKind::Comment
                    && (block.lines.start.line..=block.lines.end.line).contains(&number)
            });
            return is_comment.then(|| {
                (
                    noqa_code_items(&context, (place.range)(&context.replace)),
                    false,
                )
            });
        }
        if let Some(option) = option_line(&lines, line, cursor) {
            let parsed = self.probe(&place, &text, &option.finished_line, ProbeEnd::Line)?;
            if let Some(context) = option.context(&parsed.source_map.syntax, &lines, line) {
                let is_value = matches!(context, DirectiveContext::Value(_));
                return (trigger != Some(" ") || is_value)
                    .then(|| self.markdown_directive_items(&place, &context))?;
            }
        }
        // A probe ends at a blank line, and math that ends below one is none in it.
        let number = position.line + 1;
        let syntax = &self.tracked.get(uri)?.parsed.source_map.syntax;
        let is_in_literal = syntax.blocks.iter().any(|block| {
            let within = block.lines.start.line + 1..=block.lines.end.line;
            block.kind == BlockKind::LiteralBlock
                && block.lines.file.is_none()
                && within.contains(&number)
        });
        if is_in_literal {
            return None;
        }
        self.complete_opening(&place, &text, trigger)
    }

    /// The items for the first thing that the line of `place` opens at the cursor.
    fn complete_opening(
        &mut self,
        place: &Place,
        text: &str,
        trigger: Option<&str>,
    ) -> Option<Items> {
        let delimiters = self.myst_config(place)?.sub_delimiters;
        let delimiters = (delimiters.open, delimiters.close);
        let syntax = &self.tracked.get(place.uri)?.parsed.source_map.syntax;
        let written = place.lines[place.line];
        let is_closed = match line_without_closers(written, place.cursor) {
            Some(line) => {
                let parsed = self.probe(place, text, &line, ProbeEnd::Document)?;
                is_fence_closed(place.lines, &parsed.source_map.syntax, place.line)
            }
            None => is_fence_closed(place.lines, syntax, place.line),
        };
        let longest_run = longest_backtick_run(text);
        // Behind these a `{` starts the attributes of a link, a text or an image.
        let is_behind_markup = |name: &RoleNameContext| {
            let brace = name.replace.start.checked_sub(2);
            let before = brace.and_then(|at| written.chars().nth(at));
            before.is_some_and(|c| matches!(c, ']' | ')' | '`'))
        };
        for opening in openings(written, place.cursor, delimiters, is_closed, longest_run) {
            // A list that opens by itself is in the way where none is wanted: at
            // each word, below the backticks of a fence, behind a `<` in prose.
            let is_wanted = match (&opening.opened, trigger) {
                (Opened::Directive(DirectiveContext::Argument(_)), _) => true,
                (Opened::Substitution(it), Some(" ")) => it.typed.is_empty(),
                (Opened::Destination(it), Some(" ")) => it.typed.is_empty(),
                (Opened::Destination(it), Some("<")) => it.angled,
                (_, Some(" ")) => false,
                (Opened::RoleName(it), Some("{")) => !is_behind_markup(it),
                (Opened::Language(_), trigger) => trigger.is_none(),
                _ => true,
            };
            if !is_wanted {
                continue;
            }
            let parsed = self.probe(place, text, &opening.finished_line, opening.probe_end())?;
            if !opening.is_read_in(&parsed, place.line) {
                continue;
            }
            return match &opening.opened {
                Opened::Directive(context) => self.markdown_directive_items(place, context),
                Opened::Target(context) => self.markdown_target_items(place, context, &parsed),
                Opened::Destination(context) => {
                    self.destination_items(place, context, probed_link(&parsed.document)?)
                }
                Opened::Substitution(context) => {
                    let range = (place.range)(&context.replace);
                    let items = substitution_items(context, self.myst_config(place)?, range);
                    Some((items, false))
                }
                Opened::RoleName(context) => self.markdown_role_items(place, context, &parsed),
                Opened::Language(replace) => Some((language_items((place.range)(replace)), false)),
            };
        }
        None
    }

    /// How the page of `place` is read: as its front matter says, or, where that
    /// says nothing or cannot be read, its library.
    fn myst_config(&self, place: &Place) -> Option<&MystConfig> {
        let page = &self.tracked.get(place.uri)?.parsed.page_myst;
        if page.is_some() {
            return page.as_ref();
        }
        let model = self.projects.get(&place.project)?.model();
        Some(&model.parse_settings(Some(place.doc_path)).config.myst)
    }

    /// `text` up to `end`, parsed with `finished` for the line of `place`. A
    /// template is parsed whole, as a cut could split a block of it.
    fn probe(
        &self,
        place: &Place,
        text: &str,
        finished: &str,
        end: ProbeEnd,
    ) -> Option<PrefixParse> {
        let model = self.projects.get(&place.project)?.model();
        let settings = model.parse_settings(Some(place.doc_path));
        let end = if settings.jinja.is_some() {
            ProbeEnd::Document
        } else {
            end
        };
        Some(parse_prefix(
            place.uri,
            Some(place.doc_path),
            Some(&model.source_root),
            &probe_text(text, place.line, finished, end),
            settings,
            &self.documents,
        ))
    }

    /// The items for a directive's name, argument, option or value. A whole
    /// directive also makes the fences around it longer.
    fn markdown_directive_items(
        &mut self,
        place: &Place,
        context: &DirectiveContext,
    ) -> Option<Items> {
        let style = self.completion;
        let project = self.projects.get_mut(&place.project)?;
        let nameable = NameableFiles::of(project.model(), place.doc_path);
        let settings = project.model().parse_settings(Some(place.doc_path));
        let (domain, schema) = (settings.domain, Arc::clone(&settings.schema));
        let vocabulary = DirectiveVocabulary {
            domain,
            schema: &schema,
            index: project.project_index(),
            format: SourceFormat::Markdown,
            files: &|directory| nameable.in_directory(directory),
        };
        let at = |index: usize| (place.range)(&(index..index)).start;
        let (mut items, incomplete) = directive_items(context, &vocabulary, &at, style);
        if let DirectiveContext::Fence(name) = context
            && name.rest == FenceRest::Nothing
            && style.format == TextFormat::Snippet
        {
            let syntax = &self.tracked.get(place.uri)?.parsed.source_map.syntax;
            let character = name.fence.chars().next()?;
            let length = name.fence.len();
            let edits = longer_fences_around(place.lines, syntax, place.line, character, length);
            if !edits.is_empty() {
                for item in &mut items {
                    item.additional_text_edits = Some(edits.clone());
                }
            }
        }
        Some((items, incomplete))
    }

    /// The items for the target of the role that `parsed` has at `context`.
    fn markdown_target_items(
        &mut self,
        place: &Place,
        context: &RoleContext,
        parsed: &PrefixParse,
    ) -> Option<Items> {
        let number = |at: usize| u32::try_from(at + 1).ok();
        let at = Position::new(number(place.line)?, number(context.replace.start)?);
        let reference = reference_at(&parsed.document, at)?;
        let document = is_scoped(reference).then_some(&parsed.document);
        let range = (place.range)(&context.replace);
        let node = (document, reference);
        self.targets_of(place.uri, place.project, node, &context.typed, range)
    }

    /// The items for a role's name, with the roles defined above it.
    fn markdown_role_items(
        &self,
        place: &Place,
        context: &RoleNameContext,
        parsed: &PrefixParse,
    ) -> Option<Items> {
        let model = self.projects.get(&place.project)?.model();
        let settings = model.parse_settings(Some(place.doc_path));
        let vocabulary = RoleVocabulary {
            domain: settings.domain,
            schema: &settings.schema,
            in_force: &parsed.roles,
        };
        let range = (place.range)(&context.replace);
        let items = role_name_items(&context.typed, &vocabulary, range, &|name| {
            markdown_role_insertion(name, context.closed, self.completion.format)
        });
        Some((items, false))
    }

    /// The items for the destination `context` of a `link`: what the index has of
    /// the kind it names, and the files beside the document.
    fn destination_items(
        &mut self,
        place: &Place,
        context: &DestinationContext,
        link: ProbedLink,
    ) -> Option<Items> {
        let model = self.projects.get(&place.project)?.model();
        let nameable = NameableFiles::of(model, place.doc_path);
        let site_module = model
            .parse_settings(Some(place.doc_path))
            .site_module
            .clone();
        let files = |typed: &str, range| {
            let list = |directory: &str| nameable.in_directory(&directory.replace("%20", " "));
            file_items(typed, range, &list)
        };
        let (mut items, incomplete) = match (link, context.destination()?) {
            (ProbedLink::Link, Destination::Scheme) => {
                return Some((
                    scheme_items(&context.typed, (place.range)(&context.written)),
                    false,
                ));
            }
            (ProbedLink::Image, Destination::Named { before: 0, kind })
                if !kind.to_string().starts_with('#') =>
            {
                (
                    files(&context.typed, (place.range)(&context.written)),
                    false,
                )
            }
            (ProbedLink::Image, _) => return None,
            (ProbedLink::Link, Destination::Named { kind, before }) => {
                let start = context.written.start + before;
                let range = (place.range)(&(start..context.written.end));
                let typed = context.typed.get(before..)?.replace("%20", " ");
                let takes_files = matches!(
                    kind,
                    rinx_ast::MarkdownTarget::Path(_) | rinx_ast::MarkdownTarget::File(_)
                ) && !typed.contains('#');
                let reference = InlineNode::MarkdownLink(Box::new(MarkdownLink {
                    text: Vec::new(),
                    target: kind,
                    title: None,
                    classes: Vec::new(),
                    span: None,
                }));
                let node = (None, &reference);
                let (mut items, incomplete) =
                    self.targets_of(place.uri, place.project, node, &typed, range)?;
                if takes_files {
                    let written_in = site_module.written_in(place.doc_path);
                    let named = |label: &str| resolve_from_document(label, written_in);
                    let documents: std::collections::BTreeSet<_> =
                        items.iter().map(|item| named(&item.label)).collect();
                    let mut files = files(&typed, range);
                    files.retain(|file| !documents.contains(&named(&file.label)));
                    items.append(&mut files);
                }
                (items, incomplete)
            }
        };
        if link == ProbedLink::Link {
            let leads_there = |item: &CompletionItem| match &item.text_edit {
                Some(lsp_types::CompletionTextEdit::Edit(edit)) => {
                    let name = edit.new_text.rsplit('#').next().unwrap_or_default();
                    is_readable_name(name, context.angled)
                }
                _ => true,
            };
            items.retain(leads_there);
        }
        for item in &mut items {
            if let Some(lsp_types::CompletionTextEdit::Edit(edit)) = &mut item.text_edit {
                let written = written_destination(&edit.new_text, context.angled);
                // Filtered by what the author types, which need not be what is written.
                item.filter_text = match item.filter_text.take() {
                    Some(typed) => Some(written_destination(&typed, context.angled)),
                    None => (written != edit.new_text).then(|| written.clone()),
                };
                edit.new_text = written;
            }
        }
        Some((items, incomplete))
    }
}
