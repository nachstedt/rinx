//! The completion a request asks for: which project's index, settings and files
//! answer it, for a document in reStructuredText. [`super::markdown_completions`]
//! has one in Markdown, but for the lines it holds in an `{eval-rst}`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::{CompletionItem, CompletionList, CompletionResponse, Uri};
use rinx_ast::{Document, InlineNode, ModulePath, SourceFormat, WrittenIn, resolve_from_document};
use rinx_renderer::ReferenceResolver;

use super::projects::ProjectId;
use super::state::ServerState;
use crate::completion::{
    DirectiveContext, DirectiveVocabulary, PLACEHOLDER, ProbeEnd, RoleContext, RoleVocabulary,
    TargetQuestion, WrittenRole, directive_at, directive_items, embedded_rst, is_probed_in_literal,
    is_scoped, noqa_code_at, noqa_code_items, on_option_marker, probe_text, role_at, role_name_at,
    role_name_insertion, role_name_items, target_items,
};
use crate::diagnostics::parse_prefix;
use crate::position::{char_index_of, to_lsp_position};
use crate::project::{ParseSettings, ProjectModel};
use crate::reference_at::reference_at;
use crate::uri::file_path;

/// The characters whose typing opens something in Markdown alone.
pub(super) const MARKDOWN_TRIGGERS: [&str; 3] = ["{", "(", "#"];

/// How many names of files one answer holds at most.
const MOST_FILES: usize = 1000;

/// Where the files are that a document of a project may name.
pub(super) struct NameableFiles {
    /// The directory with the document's repository, and the document's path in it.
    own: (PathBuf, String),
    /// The directory of each module that a path of the document may name.
    modules: BTreeMap<String, PathBuf>,
}

impl NameableFiles {
    /// Of the document named `doc_path` in `model`.
    pub(super) fn of(model: &ProjectModel, doc_path: &str) -> Self {
        let (repository, path) = model.in_repository(doc_path);
        Self {
            own: (repository, path.to_string()),
            modules: model.modules(),
        }
    }

    /// The files and directories in the directory that the document names
    /// `directory`, sorted, a directory with a `/` behind its name. None are listed
    /// outside of a repository, nor hidden ones. Beside the document there are the
    /// roots of the modules too, `extdocs:/`.
    pub(super) fn in_directory(&self, directory: &str) -> Vec<String> {
        if let Some(ModulePath { module, path }) = ModulePath::parse(directory) {
            return self
                .modules
                .get(module)
                .map(|root| files_in(root, "", &format!("/{path}")))
                .unwrap_or_default();
        }
        let (repository, doc_path) = &self.own;
        let mut names = files_in(repository, doc_path, directory);
        if directory.is_empty() {
            names.extend(self.modules.keys().map(|module| format!("{module}:/")));
        }
        names
    }
}

/// What [`NameableFiles::in_directory`] lists in one `repository`, for the document
/// at `doc_path` in it.
fn files_in(repository: &Path, doc_path: &str, directory: &str) -> Vec<String> {
    let Ok(inside) = resolve_from_document(directory, WrittenIn::without_build(doc_path)) else {
        return Vec::new();
    };
    if inside.is_absolute() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(repository.join(inside)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_directory = entry.path().is_dir();
            (!name.starts_with('.')).then(|| if is_directory { name + "/" } else { name })
        })
        .collect();
    names.sort();
    names.truncate(MOST_FILES);
    names
}

/// Whether the lines above the line `line_index` of `text`, up to the nearest
/// blank one, hold the ` `` ` that a literal around the line would start with.
/// Without it, no parse is needed to tell that there is none.
fn has_literal_mark_above(text: &str, line_index: usize) -> bool {
    let above: Vec<&str> = text.lines().take(line_index).collect();
    let mut paragraph = above
        .iter()
        .rev()
        .take_while(|line| !line.trim().is_empty());
    paragraph.any(|line| line.contains("``"))
}

/// How much of a document read by `settings` a probe has: the paragraph of the
/// cursor, as a literal may end below it. A templated one is probed whole: a cut
/// could split a `{% … %}` block, and then nothing below it would render.
const fn paragraph_end(settings: &ParseSettings) -> ProbeEnd {
    if settings.jinja.is_some() {
        ProbeEnd::Document
    } else {
        ProbeEnd::Paragraph
    }
}

impl ServerState {
    /// The completion at `position` in the open document `uri`: of the
    /// reference role the cursor is in, from its project's index, or else of
    /// the directive name, option or option value it is typing, from the
    /// parser's specs — or `None` when it is in neither, or the document is
    /// not open or is in no project.
    ///
    /// The list is incomplete while the workspace scan runs, so the client
    /// asks again rather than filtering a list missing most documents.
    ///
    /// `trigger` is the character whose typing asked, if one did. A space
    /// asks only where an option's value starts: anywhere else — a role's
    /// title among them — it would pop a list up at every word.
    pub(super) fn complete(
        &mut self,
        uri: &Uri,
        position: lsp_types::Position,
        trigger: Option<&str>,
    ) -> Option<CompletionResponse> {
        let (project, doc_path) = self.locate(&file_path(uri)?)?;
        let line_index = position.line as usize;
        let text = &self.documents.get(uri)?.text;
        let mut lines: Vec<&str> = text.lines().collect();
        let embedded;
        if SourceFormat::of_path(&doc_path) == Some(SourceFormat::Markdown) {
            let syntax = &self.tracked.get(uri)?.parsed.source_map.syntax;
            let Some(rst) = embedded_rst(&lines, syntax, line_index) else {
                let (items, incomplete) =
                    self.complete_markdown(uri, project, &doc_path, position, trigger)?;
                return Some(self.completion_list(items, incomplete));
            };
            embedded = rst;
            lines = embedded.iter().map(String::as_str).collect();
        }
        // The other characters that ask are Markdown's.
        if trigger.is_some_and(|it| MARKDOWN_TRIGGERS.contains(&it)) {
            return None;
        }
        let line = lines.get(line_index).copied().unwrap_or_default();
        // The document's own library's settings, as the parser reads it: a
        // Bazel site's libraries may declare different schemas and domains.
        let settings = self
            .projects
            .get(&project)?
            .model()
            .parse_settings(Some(&doc_path));
        let schema = Arc::clone(&settings.schema);
        let domain = settings.domain;
        let cursor = char_index_of(line, position.character, self.encoding);
        let encoding = self.encoding;
        let at = |index: usize| {
            let column = u32::try_from(index + 1).unwrap_or(u32::MAX);
            to_lsp_position(
                rinx_ast::Position::new(position.line + 1, column),
                line,
                encoding,
            )
        };
        if trigger == Some(" ")
            && !matches!(
                directive_at(&lines, line_index, cursor),
                Some(DirectiveContext::Value(_) | DirectiveContext::Argument(_))
            )
            && noqa_code_at(line, cursor, SourceFormat::Rst).is_none()
        {
            return None;
        }
        let (items, incomplete) = if let Some(context) =
            noqa_code_at(line, cursor, SourceFormat::Rst)
        {
            let range = lsp_types::Range::new(at(context.replace.start), at(context.replace.end));
            (noqa_code_items(&context, range), false)
        } else if let Some(context) = role_at(line, cursor) {
            let range = lsp_types::Range::new(at(context.replace.start), at(context.replace.end));
            self.complete_target(uri, project, &doc_path, line_index, &context, range)?
        } else if let Some(context) = directive_at(&lines, line_index, cursor) {
            let style = self.completion;
            let project = self.projects.get_mut(&project)?;
            let nameable = NameableFiles::of(project.model(), &doc_path);
            let files = |directory: &str| nameable.in_directory(directory);
            let index = project.project_index();
            let vocabulary = DirectiveVocabulary {
                domain,
                schema: &schema,
                index,
                format: SourceFormat::Rst,
                files: &files,
            };
            directive_items(&context, &vocabulary, &at, style)
        } else if on_option_marker(&lines, line_index, cursor) {
            return None;
        } else {
            let context = role_name_at(line, cursor)?;
            let range = lsp_types::Range::new(at(context.replace.start), at(context.replace.end));
            let source_root = &self.projects.get(&project)?.model().source_root;
            let written = text.lines().nth(line_index).unwrap_or_default();
            let probed = context.probed_line(written);
            let probe = parse_prefix(
                uri,
                Some(&doc_path),
                Some(source_root),
                &probe_text(text, line_index, &probed, paragraph_end(settings)),
                settings,
                &self.documents,
            );
            if is_probed_in_literal(&probe.document) {
                return None;
            }
            let in_force = probe.roles;
            let vocabulary = RoleVocabulary {
                domain,
                schema: &schema,
                in_force: &in_force,
            };
            (
                role_name_items(&context.typed, &vocabulary, range, &|name| {
                    role_name_insertion(name, context.closed, self.completion.format)
                }),
                false,
            )
        };
        Some(self.completion_list(items, incomplete))
    }

    /// The answer of `items`, which are incomplete also while the workspace scan
    /// runs.
    fn completion_list(&self, items: Vec<CompletionItem>, incomplete: bool) -> CompletionResponse {
        CompletionResponse::List(CompletionList {
            is_incomplete: self.scan.is_some() || incomplete,
            items,
        })
    }

    /// The completion of the role target `context` describes, on the line
    /// `line_index` of the open document `uri`, each item written over
    /// `range` — and whether it is incomplete — or `None` when the role names
    /// no target the index resolves.
    ///
    /// The role is what the parser reads it as. A role resolved in the scope
    /// it is written in, and a bare one read as the default role, are learnt
    /// from a probe: the text above the cursor parsed with this target
    /// closed, which holds the `.. default-role::`, the module, class and
    /// program in force there. Each candidate is then resolved as the page
    /// would resolve it, from that document.
    fn complete_target(
        &mut self,
        uri: &Uri,
        project: ProjectId,
        doc_path: &str,
        line_index: usize,
        context: &RoleContext,
        range: lsp_types::Range,
    ) -> Option<(Vec<CompletionItem>, bool)> {
        let text = &self.documents.get(uri)?.text;
        let line = text.lines().nth(line_index).unwrap_or_default();
        let model = self.projects.get(&project)?.model();
        let settings = model.parse_settings(Some(doc_path));
        let schema = Arc::clone(&settings.schema);
        let named = match &context.role {
            WrittenRole::Named(name) => Some(rinx_parser::read_role(
                name,
                PLACEHOLDER,
                &rinx_parser::ParseCtx::with_domain(settings.domain).with_schema(&schema),
            )?),
            WrittenRole::Default => None,
        };
        // A bare backtick is a title reference unless a default role says
        // otherwise: the library's, or a `.. default-role::` the probe would
        // find. Prose holds many, so the probe is spared when neither can.
        if named.is_none()
            && settings.default_role.role_name().is_none()
            && !text.contains("default-role::")
            && !settings
                .prolog
                .as_ref()
                .is_some_and(|prolog| prolog.text.contains("default-role::"))
        {
            return None;
        }
        let parse_with = |finished: &str| {
            parse_prefix(
                uri,
                Some(doc_path),
                Some(&model.source_root),
                &probe_text(text, line_index, finished, paragraph_end(settings)),
                settings,
                &self.documents,
            )
        };
        if (settings.jinja.is_some() || has_literal_mark_above(text, line_index))
            && is_probed_in_literal(&parse_with(&context.probed_line(line)).document)
        {
            return None;
        }
        let probe = match &named {
            Some(reference) if !is_scoped(reference) => None,
            _ => Some(parse_with(&context.closed_line(line, PLACEHOLDER))),
        };
        let probed = match &probe {
            Some(probe) => {
                let start = u32::try_from(context.replace.start + 1).ok()?;
                let at = rinx_ast::Position::new(u32::try_from(line_index + 1).ok()?, start);
                Some((&probe.document, reference_at(&probe.document, at)?))
            }
            None => None,
        };
        let (document, reference) = match (&probed, &named) {
            (Some((document, reference)), _) => (Some(*document), *reference),
            (None, Some(reference)) => (None, reference),
            (None, None) => return None,
        };
        self.targets_of(uri, project, (document, reference), &context.typed, range)
    }

    /// The items completing `reference`, of whose target `typed` is written, each
    /// over `range`, and whether they are incomplete. It is a node of `document`,
    /// or of none, as it needs no scope, and then stands in the latest parse of
    /// `uri`.
    pub(super) fn targets_of(
        &mut self,
        uri: &Uri,
        project: ProjectId,
        (document, reference): (Option<&Document>, &InlineNode),
        typed: &str,
        range: lsp_types::Range,
    ) -> Option<(Vec<CompletionItem>, bool)> {
        let latest = &self.tracked.get(uri)?.parsed.document;
        let document = document.unwrap_or(latest);
        let doc_path = self.locate(&file_path(uri)?)?.1;
        let project = self.projects.get_mut(&project)?;
        let schema = Arc::clone(&project.model().parse_settings(Some(&doc_path)).schema);
        let config = project.site_config();
        let (index, definitions) = project.index_and_definitions();
        let resolver = ReferenceResolver::new(document, index, &config, &schema);
        Some(target_items(&TargetQuestion {
            reference,
            resolver: &resolver,
            index,
            definitions,
            schema: &schema,
            doc_path: &doc_path,
            typed,
            range,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::Workspace;
    use super::*;

    #[test]
    fn test_has_literal_mark_above_looks_through_the_paragraph_alone() {
        // When / Then
        assert!(has_literal_mark_above("a ``b\nc\nd", 2));
        assert!(!has_literal_mark_above("a ``b\n \nc\nd", 3));
        assert!(!has_literal_mark_above("a\n``b\n``c", 1));
        assert!(!has_literal_mark_above("`a`\nb", 1));
    }

    #[test]
    fn test_files_in_lists_what_a_document_can_name() {
        // Given
        let files = [
            ("a/b.md", ""),
            ("a/img/x.png", ""),
            ("a/.hidden", ""),
            ("c.txt", ""),
        ];
        let workspace = Workspace::new("files_in", &files);
        let listed = |directory| files_in(&workspace.root, "a/b.md", directory);

        // When / Then
        assert_eq!(listed(""), ["b.md", "img/"]);
        assert_eq!(listed("img/"), ["x.png"]);
        assert_eq!(listed("/"), ["a/", "c.txt"]);
        assert_eq!(listed("../"), listed("/"));
        assert_eq!(listed("../../"), Vec::<String>::new());
        assert_eq!(listed("none/"), Vec::<String>::new());
    }

    #[test]
    fn test_nameable_files_are_those_of_the_modules_too() {
        // Given
        let files = [("a/b.md", ""), ("there/img/x.png", ""), ("there/c.txt", "")];
        let workspace = Workspace::new("nameable_files", &files);
        let nameable = NameableFiles {
            own: (workspace.root.join("a"), "b.md".to_string()),
            modules: BTreeMap::from([("extdocs".to_string(), workspace.root.join("there"))]),
        };
        let listed = |directory| nameable.in_directory(directory);

        // When / Then
        assert_eq!(listed(""), ["b.md", "extdocs:/"]);
        assert_eq!(listed("/"), ["b.md"]);
        assert_eq!(listed("extdocs:/"), ["c.txt", "img/"]);
        assert_eq!(listed("extdocs:/img/"), ["x.png"]);
        assert_eq!(listed("typo:/"), Vec::<String>::new());
    }
}
