//! The completion a request asks for in a document in Markdown.
//!
//! What stands at the cursor is asked of the parser, as
//! [`crate::completion`]'s `markdown` says: each line that finishes what is typed
//! is parsed below the text above it, until one is read as it was meant.

use std::sync::Arc;

use lsp_types::{CompletionItem, Uri};
use rinx_ast::{BlockKind, SourceFormat};
use rinx_parser::{PrefixParse, front_matter_lines};

use super::completions::files_in;
use super::projects::ProjectId;
use super::state::ServerState;
use crate::completion::{
    DirectiveContext, DirectiveVocabulary, FenceRest, Opened, TextFormat, directive_items,
    is_fence_closed, longer_fences_around, noqa_code_at, noqa_code_items, openings, option_line,
    probe_text,
};
use crate::diagnostics::parse_prefix;
use crate::position::{char_index_of, line_range};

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
        if front_matter_lines(&text).is_some_and(|within| line < within.end) {
            return None;
        }
        if let Some(context) = noqa_code_at(written, cursor, SourceFormat::Markdown) {
            let number = position.line + 1;
            let parsed = self.probe(&place, &text, written)?;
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
            let parsed = self.probe(&place, &text, &option.finished_line)?;
            if let Some(context) = option.context(&parsed, &lines, line) {
                let is_value = matches!(context, DirectiveContext::Value(_));
                return (trigger != Some(" ") || is_value)
                    .then(|| self.markdown_directive_items(&place, &context))?;
            }
        }
        // The text above the line has no end yet of math that starts there, and
        // without one it is none.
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
        let syntax = &self.tracked.get(place.uri)?.parsed.source_map.syntax;
        let is_closed = is_fence_closed(place.lines, syntax, place.line);
        let written = place.lines[place.line];
        for opening in openings(written, place.cursor, is_closed) {
            // A list at each word would be in the way.
            let is_argument = matches!(
                opening.opened,
                Opened::Directive(DirectiveContext::Argument(_))
            );
            if trigger == Some(" ") && !is_argument {
                continue;
            }
            let parsed = self.probe(place, text, &opening.finished_line)?;
            if !opening.is_read_in(&parsed, place.line) {
                continue;
            }
            let Opened::Directive(context) = &opening.opened;
            return self.markdown_directive_items(place, context);
        }
        None
    }

    /// `text` up to the line of `place`, parsed with `finished` for that line. A
    /// template is parsed whole, as a cut could split a block of it.
    fn probe(&self, place: &Place, text: &str, finished: &str) -> Option<PrefixParse> {
        let model = self.projects.get(&place.project)?.model();
        let settings = model.parse_settings(Some(place.doc_path));
        Some(parse_prefix(
            place.uri,
            Some(place.doc_path),
            Some(&model.source_root),
            &probe_text(text, place.line, finished, settings.jinja.is_some()),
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
        let source_root = project.model().source_root.clone();
        let settings = project.model().parse_settings(Some(place.doc_path));
        let (domain, schema) = (settings.domain, Arc::clone(&settings.schema));
        let vocabulary = DirectiveVocabulary {
            domain,
            schema: &schema,
            index: project.project_index(),
            format: SourceFormat::Markdown,
            files: &|directory| files_in(&source_root, place.doc_path, directory),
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
}
