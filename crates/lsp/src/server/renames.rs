//! Renaming a label, an entity id or an equation label across its project:
//! `textDocument/prepareRename` and `textDocument/rename` (roadmap #31).
//!
//! What the cursor names is what find-references asks ([`ServerState::
//! use_targets_at`]), and the places rewritten are its definition's name and
//! every use [`crate::project::Project::uses_of`] lists, each narrowed to the
//! name's characters by [`crate::rename`]. Every place is read and checked
//! before an edit is offered, so a rename either rewrites all of them or is
//! refused with the reason; there is no partial rename.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use lsp_types::{
    DocumentChangeOperation, DocumentChanges, OneOf, OptionalVersionedTextDocumentIdentifier,
    PrepareRenameResponse, TextDocumentEdit, TextEdit, Uri, WorkspaceEdit,
};
use rayon::prelude::*;
use rinx_analyzer::DocumentAnalysis;
use rinx_ast::{InventorySelector, Namespace, Position, SectionId, Span, TargetName};
use rinx_entity::EntitySchema;
use rinx_index::{DefinitionKey, NameLookup, NameRange, NamesView, ProjectIndex};
use rinx_parser::PrefixParse;

use super::projects::ProjectId;
use super::state::{ServerState, file_text};
use crate::diagnostics::{parse_prefix, parse_source};
use crate::documents::DocumentStore;
use crate::position::to_lsp_range;
use crate::project::{
    ChangedLink, DefinitionLocation, IndexedDocument, LinkChange, Project, UseForm, UseSite,
    UseTarget,
};
use crate::rename::{
    NamePlace, RenameRefusal, Renamed, definition_name_place, reads_as_before, use_name_place,
    with_new_name,
};
use crate::uri::file_uri;

/// How a client takes a workspace edit: as versioned document changes, when
/// it announces `workspace.workspaceEdit.documentChanges` — creating the
/// files one names too, when it announces `resourceOperations` holding
/// `create` — else by URI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditShape {
    CreatingFiles,
    Versioned,
    ByUri,
}

/// Every place a rename would rewrite, found and checked.
struct RenamePlan {
    /// Every definition its name makes, the one the cursor is on first.
    names: Vec<Renamed>,
    /// The file that defines it.
    definition: PathBuf,
    /// The document whose page has the definition.
    doc_path: String,
    project: ProjectId,
    places: Vec<Placed>,
    /// The one of `places` the cursor is on, in the cursor's document.
    under_cursor: NamePlace,
}

/// One place a name stands, in a file.
struct Placed {
    path: PathBuf,
    place: NamePlace,
}

/// Where the cursor is: a file, and the place in it as the parser counts it.
struct Cursor {
    path: PathBuf,
    at: Position,
}

impl Cursor {
    /// Whether it is on what the file at `path` holds from `start` up to
    /// `end`.
    fn is_in(&self, path: &Path, start: Position, end: Position) -> bool {
        self.path == path && start <= self.at && self.at < end
    }

    /// Whether it is on `use_site` in the file at `path`. Behind the last
    /// character of a listed id it still is, as a hover on one has it.
    fn is_on_use(&self, path: &Path, use_site: &UseSite) -> bool {
        self.is_in(path, use_site.start, use_site.end)
            || (use_site.form == UseForm::ListedId && self.path == path && self.at == use_site.end)
    }

    /// Whether it is on the definition at `site`, or anywhere on the lines of
    /// its `name`: an option naming its directive (`:name:`, `:id:`) need not
    /// be in the definition's range.
    fn is_on_definition(&self, site: &DefinitionLocation, name: NameRange) -> bool {
        self.is_in(&site.path, site.start, site.end)
            || (self.path == site.path && (name.start.line..=name.end.line).contains(&self.at.line))
    }
}

impl RenamePlan {
    /// The places of each file, if all can have `new_name` written in them.
    fn places_holding(
        &self,
        new_name: &str,
    ) -> Result<BTreeMap<&Path, Vec<&NamePlace>>, RenameRefusal> {
        let mut places: BTreeMap<&Path, Vec<&NamePlace>> = BTreeMap::new();
        for placed in &self.places {
            if !placed.place.can_hold(new_name) {
                return Err(RenameRefusal::InvalidName {
                    name: new_name.to_string(),
                    reason: "a link of Markdown that leads to it cannot write this name",
                });
            }
            places.entry(&placed.path).or_default().push(&placed.place);
        }
        Ok(places)
    }
}

impl ServerState {
    /// The name under `position` in the open document `uri` and how it is
    /// written there, when a rename of what it names would succeed short of
    /// a new name — `None` where the cursor names nothing.
    ///
    /// # Errors
    ///
    /// Why what the cursor names cannot be renamed.
    pub(super) fn prepare_rename(
        &mut self,
        uri: &Uri,
        position: lsp_types::Position,
    ) -> Result<Option<PrepareRenameResponse>, RenameRefusal> {
        let Some(plan) = self.rename_plan(uri, position)? else {
            return Ok(None);
        };
        let Some(open) = self.documents.get(uri) else {
            return Ok(None);
        };
        let under = plan.under_cursor;
        let span = Span::new(under.start, under.end);
        Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
            range: to_lsp_range(span, &open.text, self.encoding),
            placeholder: under.written,
        }))
    }

    /// The edit renaming what `position` in the open document `uri` names to
    /// `new_name`, in every file that writes it — `None` where the cursor
    /// names nothing.
    ///
    /// # Errors
    ///
    /// Why it cannot be renamed, or not to `new_name`.
    pub(super) fn rename(
        &mut self,
        uri: &Uri,
        position: lsp_types::Position,
        new_name: &str,
    ) -> Result<Option<WorkspaceEdit>, RenameRefusal> {
        let Some(plan) = self.rename_plan(uri, position)? else {
            return Ok(None);
        };
        let new_name = new_name.trim();
        let renames = plan
            .names
            .iter()
            .map(|old| Ok((old, old.check_new_name(new_name)?.1)))
            .collect::<Result<Vec<_>, _>>()?;
        let Some(project) = self.projects.get_mut(&plan.project) else {
            return Ok(None);
        };
        let schema = std::sync::Arc::clone(&project.model().settings.parse.schema);
        let source_root = project.model().source_root.clone();
        let index = project.project_index();
        for (old, new) in &renames {
            check_free(index, &plan.doc_path, old, new, new_name)?;
            check_id_pattern(index, &schema, old, new)?;
        }
        let places = plan.places_holding(new_name)?;
        let mut edits: BTreeMap<PathBuf, Vec<TextEdit>> = BTreeMap::new();
        let mut new_texts = BTreeMap::new();
        for (path, places) in places {
            let Some(text) = file_text(&self.documents, path) else {
                return Err(RenameRefusal::Unreadable {
                    path: path.to_path_buf(),
                });
            };
            let defines = path == plan.definition;
            let parsed = |text: &str| {
                let doc_path = project.doc_path_of(path);
                let settings = project.model().parse_settings(doc_path.as_deref());
                let uri = file_uri(path)?;
                let root = Some(source_root.as_path());
                let open = &self.documents;
                Some(parse_prefix(
                    &uri,
                    doc_path.as_deref(),
                    root,
                    text,
                    settings,
                    open,
                ))
            };
            let renamed_text = with_new_name(&text, &places, new_name);
            if let (Some(before), Some(after)) = (parsed(&text), parsed(&renamed_text))
                && !is_read_back(&before, &after, if defines { &renames } else { &[] })
            {
                return Err(RenameRefusal::Unwritable {
                    path: path.to_path_buf(),
                    name: new_name.to_string(),
                });
            }
            let file_edits = places.iter().map(|place| {
                let span = Span::new(place.start, place.end);
                TextEdit::new(
                    to_lsp_range(span, &text, self.encoding),
                    place.replacement(new_name),
                )
            });
            edits.insert(path.to_path_buf(), file_edits.collect());
            new_texts.insert(path.to_path_buf(), renamed_text);
        }
        let changed = documents_with(project, &self.documents, new_texts);
        if let Some(defining) = changed.get(&plan.doc_path) {
            let defined = defining.analysis.index_fragment();
            for (old, new) in &renames {
                // HTML that links an id the page keeps stays right.
                let kept = new.anchor(defined.names_seen_in(&plan.doc_path));
                check_html_links(project, &plan.doc_path, old, kept.as_deref())?;
            }
        }
        let keys: Vec<_> = renames
            .iter()
            .map(|(old, new)| (old.key(), new.key()))
            .collect();
        let renamed_keys: Vec<_> = keys
            .iter()
            .map(|(old, new)| LinkChange {
                doc_path: &plan.doc_path,
                old,
                new,
            })
            .collect();
        if let Some(link) = project.link_changed_by(changed, &renamed_keys) {
            return Err(refusal_for(link, plan.under_cursor.written, new_name));
        }
        Ok(Some(self.workspace_edit(edits)))
    }

    /// Every place renaming what `position` in `uri` names would rewrite,
    /// each read and checked against its text — `None` where the cursor
    /// names nothing.
    ///
    /// Both requests ask this, so a rename is offered exactly where one is
    /// made, and only of a name the cursor is on: a use leading to the
    /// definition through an alias writes the alias's name, and is refused.
    fn rename_plan(
        &mut self,
        uri: &Uri,
        position: lsp_types::Position,
    ) -> Result<Option<RenamePlan>, RenameRefusal> {
        let (Some(path), Some(at)) = (crate::uri::file_path(uri), self.position_in(uri, position))
        else {
            return Ok(None);
        };
        let cursor = Cursor { path, at };
        let Some((targets, project_id)) = self.use_targets_at(uri, position) else {
            return Ok(None);
        };
        // A `:glob:` entry leads to several documents, all of them documents.
        let [target] = targets.as_slice() else {
            return Err(RenameRefusal::Document);
        };
        let renamed = Renamed::of(target.definition.as_ref())?;
        let Some(project) = self.projects.get_mut(&project_id) else {
            return Ok(None);
        };
        let (site, name) = renamable_site(project, target, &renamed)?;
        let index = project.project_index();
        let labels = index.names_seen_in(&target.doc_path).own_labels();
        let aliases = labels.filter(|label| label.is_alias());
        let aliases: BTreeSet<_> = aliases.map(|label| label.name().clone()).collect();
        let namespace = index.namespace_of(&target.doc_path).clone();
        let mut texts: HashMap<PathBuf, Option<String>> = HashMap::new();
        let mut text_of = |path: &PathBuf| {
            texts
                .entry(path.clone())
                .or_insert_with(|| file_text(&self.documents, path).map(Cow::into_owned))
                .clone()
                .ok_or_else(|| RenameRefusal::Unreadable { path: path.clone() })
        };
        let definition = text_of(&site.path)?;
        let defined = checked(
            &renamed,
            site.path.clone(),
            definition_name_place(&definition, name),
            (name.start, name.end),
        )
        .map_err(|refusal| with_true_reason(refusal, project, &self.documents))?;
        let mut under_cursor = cursor
            .is_on_definition(&site, name)
            .then(|| defined.place.clone());
        let mut places = vec![defined];
        let named = uses_by_name(project, target, renamed);
        let uses = named
            .iter()
            .flat_map(|(name, uses)| uses.iter().map(move |use_site| (name, use_site)));
        for (renamed, use_site) in uses {
            let Some(path) = use_site.path.clone() else {
                return Err(RenameRefusal::InPrologOrEpilog {
                    name: renamed.name().to_string(),
                });
            };
            let on_use = cursor.is_on_use(&path, use_site);
            let (path, start, end) = holder_of_name(use_site, path);
            let text = text_of(&path)?;
            let mut place = place_in_use(renamed, &use_site.form, &text, (start, end));
            let written = place.as_ref().map(|place| place.written.as_str());
            let unprefixed = written
                .filter(|written| !renamed.is_named_by(written))
                .and_then(|written| behind_prefix(written, &namespace));
            let written = unprefixed.or(written);
            if goes_through_an_alias(&use_site.form, written, renamed, &aliases) {
                if on_use {
                    return Err(RenameRefusal::ThroughAlias {
                        name: renamed.name().to_string(),
                    });
                }
                continue;
            }
            if unprefixed.is_some_and(|name| renamed.is_named_by(name)) {
                let prefix = namespace.name().unwrap_or_default();
                place = place.and_then(|place| place.behind_prefix(prefix, &text));
                if place.is_none() {
                    return Err(RenameRefusal::Escaped {
                        path,
                        line: start.line,
                        name: renamed.name().to_string(),
                    });
                }
            }
            let rewritten = checked_use(renamed, &use_site.form, path, place, (start, end))
                .map_err(|refusal| with_true_reason(refusal, project, &self.documents))?;
            // A use may stand within the definition, as in its title.
            if on_use {
                under_cursor = Some(shown_in_use(use_site, &rewritten.place));
            }
            places.push(rewritten);
        }
        let Some(under_cursor) = under_cursor else {
            return Ok(None);
        };
        check_inside(&self.folders, &places)?;
        // A fragment two documents include holds each of its uses twice.
        places.sort_by_key(|placed| (placed.path.clone(), placed.place.start));
        places.dedup_by(|a, b| a.path == b.path && a.place == b.place);
        Ok(Some(RenamePlan {
            names: named.into_iter().map(|(name, _)| name).collect(),
            definition: site.path,
            doc_path: target.doc_path.clone(),
            project: project_id,
            places,
            under_cursor,
        }))
    }

    /// `edits` as the client takes a workspace edit: versioned per document,
    /// or by URI.
    pub(super) fn workspace_edit(&self, edits: BTreeMap<PathBuf, Vec<TextEdit>>) -> WorkspaceEdit {
        self.versioned_edit(edits.into_iter().filter_map(|(path, edits)| {
            let version = self.documents.get_by_path(&path).map(|open| open.version);
            Some((file_uri(&path)?, version, edits))
        }))
    }

    /// `edits` of the document at `uri`, which need not be a file (an
    /// untitled buffer is not), as the client takes a workspace edit.
    pub(super) fn document_edit(&self, uri: &Uri, edits: Vec<TextEdit>) -> WorkspaceEdit {
        let version = self.documents.get(uri).map(|open| open.version);
        self.versioned_edit([(uri.clone(), version, edits)])
    }

    /// Each document's `edits`, under the version it is open at, in the
    /// shape the client announced.
    fn versioned_edit(
        &self,
        edits: impl IntoIterator<Item = (Uri, Option<i32>, Vec<TextEdit>)>,
    ) -> WorkspaceEdit {
        let edits = edits.into_iter();
        if self.edit_shape == EditShape::ByUri {
            return WorkspaceEdit {
                changes: Some(edits.map(|(uri, _, edits)| (uri, edits)).collect()),
                ..WorkspaceEdit::default()
            };
        }
        let operations = edits
            .map(|(uri, version, edits)| {
                DocumentChangeOperation::Edit(TextDocumentEdit {
                    text_document: OptionalVersionedTextDocumentIdentifier { uri, version },
                    edits: edits.into_iter().map(OneOf::Left).collect(),
                })
            })
            .collect();
        WorkspaceEdit {
            document_changes: Some(DocumentChanges::Operations(operations)),
            ..WorkspaceEdit::default()
        }
    }
}

/// Where `target`, called `renamed`, is defined in `project`, and its name there.
///
/// # Errors
///
/// Fails for a name that leads nowhere, and for one that no file is known to write.
fn renamable_site(
    project: &mut Project,
    target: &UseTarget,
    renamed: &Renamed,
) -> Result<(DefinitionLocation, NameRange), RenameRefusal> {
    let name = || renamed.name().to_string();
    let names = project.project_index().names_seen_in(&target.doc_path);
    if is_contested(names, renamed) {
        return Err(RenameRefusal::Ambiguous { name: name() });
    }
    let site = project
        .definitions()
        .site(&target.doc_path, &renamed.key())
        .ok_or_else(|| RenameRefusal::UnknownSite { name: name() })?;
    let written = site.name.ok_or_else(|| refusal_without_name(renamed))?;
    Ok((site, written))
}

/// Why `renamed`, whose name's characters the parser did not place, is not
/// renamed.
fn refusal_without_name(renamed: &Renamed) -> RenameRefusal {
    match renamed {
        Renamed::Entity(id) => RenameRefusal::UnwrittenId {
            id: id.as_str().to_string(),
        },
        Renamed::Label(_) | Renamed::Equation(_) => RenameRefusal::UnknownSite {
            name: renamed.name().to_string(),
        },
    }
}

/// The uses in `project` of `target`, which is called `renamed`, and of what else
/// its name defines, by what the name is there.
fn uses_by_name(
    project: &mut Project,
    target: &UseTarget,
    renamed: Renamed,
) -> Vec<(Renamed, Vec<UseSite>)> {
    let mut named = vec![(renamed, project.uses_of(target))];
    if let Some(other) = project.also_named(target)
        && let Ok(renamed) = Renamed::of(other.definition.as_ref())
    {
        named.push((renamed, project.uses_of(&other)));
    }
    named
}

/// Refuses when raw HTML links `renamed`, which the document `doc_path`
/// defines, by an id other than `kept`, the one it has afterwards: the HTML
/// goes to the page as written, and only the line of its tag is known.
fn check_html_links(
    project: &mut Project,
    doc_path: &str,
    renamed: &Renamed,
    kept: Option<&str>,
) -> Result<(), RenameRefusal> {
    let Some(anchor) = renamed.anchor(project.project_index().names_seen_in(doc_path)) else {
        return Ok(());
    };
    if kept == Some(anchor.as_str()) {
        return Ok(());
    }
    // A heading of this id keeps it under any name its label gets.
    let heading = DefinitionKey::Section(SectionId::from_title(&anchor));
    if project.definitions().site(doc_path, &heading).is_some() {
        return Ok(());
    }
    let name = renamed.name().to_string();
    match project.html_link_to(doc_path, &anchor) {
        None => Ok(()),
        Some((None, _)) => Err(RenameRefusal::InPrologOrEpilog { name }),
        Some((Some(path), at)) => Err(RenameRefusal::Unplaced {
            path,
            line: at.line,
            name,
        }),
    }
}

/// The documents of `project` that `texts`, the new texts of some files, change,
/// parsed with them: each that is one of the files or reads one. Every other
/// file is as it is in `open` or on the disk.
fn documents_with(
    project: &Project,
    open: &DocumentStore,
    texts: BTreeMap<PathBuf, String>,
) -> BTreeMap<String, IndexedDocument> {
    let mut changed = BTreeSet::new();
    let mut open = open.clone();
    for (path, text) in texts {
        changed.extend(project.doc_path_of(&path));
        changed.extend(project.readers_of(&path));
        if let Some(uri) = open.uri_of(&path).cloned().or_else(|| file_uri(&path)) {
            open.open(uri, 0, text);
        }
    }
    let parsed = |doc_path: String| {
        let path = project.path_of(&doc_path);
        let text = file_text(&open, &path)?;
        let model = project.model();
        let parsed = parse_source(
            &file_uri(&path)?,
            Some(&doc_path),
            Some(&model.source_root),
            &text,
            model.parse_settings(Some(&doc_path)),
            &open,
        );
        let indexed = IndexedDocument::of(
            path,
            &parsed.document,
            &parsed.source_map,
            &parsed.reads,
            model,
        );
        Some((doc_path, indexed))
    };
    changed.into_par_iter().filter_map(parsed).collect()
}

/// The file and the range that have the name used at `use_site`, in the file at
/// `path`: the use itself, or for a link its destination, which stands in a link
/// definition if it names one. The range is empty where the place is not known.
fn holder_of_name(use_site: &UseSite, path: PathBuf) -> (PathBuf, Position, Position) {
    match &use_site.form {
        UseForm::Link(Some(at)) => (at.path.clone(), at.start, at.end),
        UseForm::Link(None) => (path, use_site.start, use_site.start),
        _ => (path, use_site.start, use_site.end),
    }
}

/// Where `renamed` is named in a use written as `form` from `start` to `end` of
/// `text`. A link that has its id in place of its name names it too.
fn place_in_use(
    renamed: &Renamed,
    form: &UseForm,
    text: &str,
    (start, end): (Position, Position),
) -> Option<NamePlace> {
    let mut place = use_name_place(form, text, start, end)?;
    if matches!(form, UseForm::Link(_)) && renamed.has_id(&place.written) {
        place.written = renamed.name().to_string();
    }
    Some(place)
}

/// `place`, the name used at `use_site`, as it is shown to someone whose cursor
/// is there: over the whole use, when the name stands elsewhere.
fn shown_in_use(use_site: &UseSite, place: &NamePlace) -> NamePlace {
    let mut shown = place.clone();
    if place.start < use_site.start || use_site.end < place.end {
        (shown.start, shown.end) = (use_site.start, use_site.end);
    }
    shown
}

/// `place` as [`checked`] has it, for a use written as `form`, which may be known
/// to write the name with an escape.
fn checked_use(
    renamed: &Renamed,
    form: &UseForm,
    path: PathBuf,
    place: Option<NamePlace>,
    (start, end): (Position, Position),
) -> Result<Placed, RenameRefusal> {
    if *form == UseForm::EscapedId && start != end {
        return Err(RenameRefusal::Escaped {
            path,
            line: start.line,
            name: renamed.name().to_string(),
        });
    }
    checked(renamed, path, place, (start, end))
}

/// `place`, found in the file at `path` for a construct from `start` to `end`,
/// when it names `renamed`. A construct that takes no characters is one that the
/// parser knows no place of its own for.
fn checked(
    renamed: &Renamed,
    path: PathBuf,
    place: Option<NamePlace>,
    (start, end): (Position, Position),
) -> Result<Placed, RenameRefusal> {
    match place {
        Some(place) if renamed.is_named_by(&place.written) => Ok(Placed { path, place }),
        _ if start == end => Err(RenameRefusal::Unplaced {
            path,
            line: start.line,
            name: renamed.name().to_string(),
        }),
        // No name has a backslash, so one here is from an escape.
        Some(place) if place.written.contains('\\') => Err(RenameRefusal::Escaped {
            path,
            line: place.start.line,
            name: renamed.name().to_string(),
        }),
        _ => Err(RenameRefusal::Stale {
            path,
            line: start.line,
            name: renamed.name().to_string(),
        }),
    }
}

/// `refusal`, but for a file taken to have changed unseen that did not: then the
/// name is written otherwise than it reads, as in a cell of CSV data, whose
/// quotes and escapes can be any character.
fn with_true_reason(
    refusal: RenameRefusal,
    project: &Project,
    open: &DocumentStore,
) -> RenameRefusal {
    let RenameRefusal::Stale { path, line, name } = refusal else {
        return refusal;
    };
    let text = file_text(open, &path).map(Cow::into_owned);
    let read_again = text.map(|text| {
        let texts = BTreeMap::from([(path.clone(), text)]);
        documents_with(project, open, texts)
    });
    if read_again.is_some_and(|parsed| project.is_unchanged_in(&parsed)) {
        RenameRefusal::Escaped { path, line, name }
    } else {
        RenameRefusal::Stale { path, line, name }
    }
}

/// Refuses `places` when one is in a file outside every one of `folders`,
/// the workspace's — where any file will do when it has none.
fn check_inside(folders: &[PathBuf], places: &[Placed]) -> Result<(), RenameRefusal> {
    let inside = |placed: &&Placed| folders.iter().any(|root| placed.path.starts_with(root));
    match places.iter().find(|placed| !inside(placed)) {
        Some(outside) if !folders.is_empty() => Err(RenameRefusal::OutsideWorkspace {
            path: outside.path.clone(),
        }),
        _ => Ok(()),
    }
}

/// The name that `written` has behind the prefix `namespace`, if it has that one.
fn behind_prefix<'w>(written: &'w str, namespace: &Namespace) -> Option<&'w str> {
    let (prefix, name) = written.split_once(':')?;
    (Some(prefix) == namespace.name()).then_some(name)
}

/// Whether a use written as `form`, holding the name `written`, reaches
/// `renamed` through one of the project's `aliases`, so that it stays as it
/// is: it writes the alias's name, or none, and the alias's own line is the
/// use that is rewritten.
fn goes_through_an_alias(
    form: &UseForm,
    written: Option<&str>,
    renamed: &Renamed,
    aliases: &BTreeSet<TargetName>,
) -> bool {
    match form {
        UseForm::Named(name) => !renamed.is_named_by(name.as_str()),
        UseForm::Anonymous => true,
        UseForm::Role | UseForm::Link(_) => written.is_some_and(|written| {
            !renamed.is_named_by(written) && aliases.contains(&TargetName::new(written))
        }),
        UseForm::TocEntry | UseForm::ListedId | UseForm::EscapedId | UseForm::Name => false,
    }
}

/// Whether `after`, the parse of a file with the new name in it, has the markup
/// of `before` and, for the file defining the old name, defines the new one
/// instead: `definitions` holds the two of each definition. A fragment that only
/// its includer reads as it is meant defines neither.
fn is_read_back(
    before: &PrefixParse,
    after: &PrefixParse,
    definitions: &[(&Renamed, Renamed)],
) -> bool {
    let defines = |parsed: &PrefixParse, name: &Renamed| {
        let analysis = DocumentAnalysis::of(&parsed.document, Some(&parsed.source_map));
        analysis.definition_sites().get(&name.key()).is_some()
    };
    reads_as_before(&before.source_map.syntax, &after.source_map.syntax)
        && definitions
            .iter()
            .all(|(old, new)| !defines(before, old) || defines(after, new))
}

/// Why `old` cannot become `new_name`, as `link` would lead somewhere else.
fn refusal_for(link: ChangedLink, old: String, new_name: &str) -> RenameRefusal {
    if link.before.is_none() && !link.leads_to_renamed {
        RenameRefusal::EndsClash { name: old, link }
    } else {
        RenameRefusal::ChangesLink {
            name: new_name.to_string(),
            link,
        }
    }
}

/// Whether two documents define `renamed`, which therefore leads nowhere.
fn is_contested(names: NamesView<'_>, renamed: &Renamed) -> bool {
    match renamed {
        Renamed::Label(name) => names.own_contested_label(name).is_some(),
        Renamed::Equation(name) => {
            matches!(names.own_step().equation(name), NameLookup::Contested(_))
        }
        Renamed::Entity(id) => {
            names.index().contested_entities.contains_key(id)
                || names
                    .own_contested_label(&TargetName::new(id.as_str()))
                    .is_some()
        }
    }
}

/// Whether `new`, the definition renaming `old` to `new_name` gives, is free
/// in `index`, where the document at `doc_path` defines it: no other definition of its kind, and for an entity no label
/// of its name, which every entity also is. The same definition spelled
/// differently — a label's case — is the definition itself.
fn check_free(
    index: &ProjectIndex,
    doc_path: &str,
    old: &Renamed,
    new: &Renamed,
    new_name: &str,
) -> Result<(), RenameRefusal> {
    if new == old {
        return Ok(());
    }
    let names = index.names_seen_in(doc_path);
    let is_label = |name| {
        let mut steps = names.steps(&InventorySelector::Any);
        steps.any(|step| !step.label(name).is_missing())
    };
    let taken = match new {
        Renamed::Label(name) => is_label(name),
        Renamed::Equation(name) => !names.own_step().equation(name).is_missing(),
        Renamed::Entity(id) => {
            let label = TargetName::new(id.as_str());
            let own_label =
                matches!(old, Renamed::Entity(old) if TargetName::new(old.as_str()) == label);
            index.entities.contains_key(id)
                || index.contested_entities.contains_key(id)
                || (!own_label && is_label(&label))
        }
    };
    if taken {
        return Err(RenameRefusal::Taken {
            name: new_name.to_string(),
        });
    }
    Ok(())
}

/// Refuses `new` for the entity `old` when its type in `schema` asks for other
/// ids. Nothing else has a pattern to follow.
fn check_id_pattern(
    index: &ProjectIndex,
    schema: &EntitySchema,
    old: &Renamed,
    new: &Renamed,
) -> Result<(), RenameRefusal> {
    if let (Renamed::Entity(old), Renamed::Entity(new)) = (old, new)
        && let Some(record) = index.entities.get(old)
        && let Some(entity_type) = schema.entity_type(&record.type_name)
    {
        entity_type
            .id
            .check_pattern(new)
            .map_err(|mismatch| RenameRefusal::IdPattern {
                id: mismatch.id,
                pattern: mismatch.pattern,
            })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::LinkDestination;

    #[test]
    fn test_goes_through_an_alias_tells_a_use_writing_an_alias_s_name_or_none() {
        // Given
        let install = Renamed::Label(TargetName::new("install"));
        let aliases = BTreeSet::from([TargetName::new("docs")]);
        let through = |form: &UseForm, written: Option<&str>| {
            goes_through_an_alias(form, written, &install, &aliases)
        };
        let named = |name: &str| UseForm::Named(TargetName::new(name));

        // When / Then
        assert!(through(&named("docs"), Some("docs")));
        assert!(through(&UseForm::Anonymous, None));
        assert!(through(&UseForm::Role, Some("Docs")));
        assert!(!through(&named("Install"), Some("Install")));
        assert!(!through(&UseForm::Role, Some("Install")));
        // Neither the label's name nor an alias: a stale place, not a detour.
        assert!(!through(&UseForm::Role, Some("other")));
    }

    #[test]
    fn test_behind_prefix_takes_that_of_the_namespace_only() {
        // Given
        let ext = Namespace::try_from("ext".to_string()).unwrap();
        let other = Namespace::try_from("other".to_string()).unwrap();

        // When / Then
        assert_eq!(behind_prefix("ext:a:b", &ext), Some("a:b"));
        assert_eq!(behind_prefix("ext:a", &other), None);
        assert_eq!(behind_prefix("ext:a", &Namespace::UNNAMED), None);
        assert_eq!(behind_prefix("a", &ext), None);
    }

    /// A link on line 1 whose destination stands at `destination`.
    fn link(destination: Option<(u32, u32, u32)>) -> UseSite {
        let path = PathBuf::from("/project/a.md");
        UseSite {
            path: Some(path.clone()),
            start: Position::new(1, 1),
            end: Position::new(1, 12),
            form: UseForm::Link(destination.map(|(line, from, to)| LinkDestination {
                path,
                start: Position::new(line, from),
                end: Position::new(line, to),
            })),
        }
    }

    #[test]
    fn test_the_name_of_a_link_stands_in_its_destination() {
        // Given
        let path = PathBuf::from("/project/a.md");
        let install = Renamed::Label(TargetName::new("in stall"));
        let text = "[t][r]\n\n[r]: #in-stall\n";
        let known = link(Some((3, 6, 15)));

        // When
        let (_, start, end) = holder_of_name(&known, path.clone());
        let place = place_in_use(&install, &known.form, text, (start, end)).expect("a place");

        // Then
        assert_eq!(place.written, "in stall");
        assert_eq!(
            (place.start, place.end),
            (Position::new(3, 7), Position::new(3, 15))
        );
        let shown = shown_in_use(&known, &place);
        assert_eq!(
            (shown.start, shown.end),
            (Position::new(1, 1), Position::new(1, 12))
        );
        let (_, start, end) = holder_of_name(&link(None), path);
        assert_eq!(start, end);
    }

    #[test]
    fn test_an_escape_is_the_reason_only_where_one_writes_the_name() {
        // Given
        let id = Renamed::Entity(rinx_ast::EntityId::new("R_1").unwrap());
        let range = (Position::new(3, 1), Position::new(3, 4));
        let refusal = |form: &UseForm, written: Option<&str>, range| {
            let place = written.map(|written| NamePlace {
                start: Position::new(4, 2),
                end: Position::new(4, 5),
                written: written.to_string(),
                form: crate::rename::NameForm::Plain,
            });
            checked_use(&id, form, PathBuf::from("/a.md"), place, range)
                .map(|placed| placed.place.written)
        };
        let escaped = |line| {
            Err(RenameRefusal::Escaped {
                path: PathBuf::from("/a.md"),
                line,
                name: "R_1".to_string(),
            })
        };

        // When / Then
        let listed = |written| refusal(&UseForm::ListedId, Some(written), range);
        assert_eq!(listed("R_1"), Ok("R_1".to_string()));
        assert_eq!(listed("R_\\"), escaped(4));
        assert!(matches!(listed("R_2"), Err(RenameRefusal::Stale { .. })));
        assert_eq!(refusal(&UseForm::EscapedId, None, range), escaped(3));
        // In what a substitution inserts, all places are its own.
        let inserted = refusal(&UseForm::EscapedId, None, (range.0, range.0));
        assert!(matches!(inserted, Err(RenameRefusal::Unplaced { .. })));
    }

    #[test]
    fn test_cursor_is_on_a_definition_in_its_range_or_on_its_name_s_line() {
        // Given — a definition on line 1, named by an option on line 3
        let site = DefinitionLocation {
            path: PathBuf::from("/project/a.rst"),
            start: Position::new(1, 1),
            end: Position::new(1, 10),
            name: None,
        };
        let name = NameRange {
            start: Position::new(3, 11),
            end: Position::new(3, 15),
        };
        let on = |path: &str, line, column| {
            Cursor {
                path: PathBuf::from(path),
                at: Position::new(line, column),
            }
            .is_on_definition(&site, name)
        };

        // When / Then
        assert!(on("/project/a.rst", 1, 9));
        assert!(!on("/project/a.rst", 1, 10));
        assert!(!on("/project/a.rst", 2, 4));
        assert!(on("/project/a.rst", 3, 4));
        assert!(!on("/project/b.rst", 1, 9));
        assert!(!on("/project/b.rst", 3, 11));
    }

    #[test]
    fn test_refusal_for_names_the_name_that_the_link_writes() {
        // Given
        let link = |before: Option<&str>, leads_to_renamed| ChangedLink {
            path: None,
            line: 3,
            before: before.map(str::to_string),
            after: Some("the label 'x'".to_string()),
            leads_to_renamed,
        };

        // When
        let refused = |link| refusal_for(link, "old".to_string(), "new").to_string();

        // Then
        assert!(refused(link(None, false)).starts_with("'old' is defined more than once"));
        assert!(refused(link(None, true)).starts_with("'new' is what a link"));
        assert!(refused(link(Some("it"), false)).starts_with("with the name 'new'"));
    }

    #[test]
    fn test_check_inside_refuses_a_place_outside_every_folder() {
        // Given
        let folders = [PathBuf::from("/project"), PathBuf::from("/shared")];
        let placed = |path: &str| Placed {
            path: PathBuf::from(path),
            place: NamePlace {
                start: Position::new(1, 1),
                end: Position::new(1, 2),
                written: "a".to_string(),
                form: crate::rename::NameForm::Plain,
            },
        };

        // When / Then
        let inside = [placed("/project/a.rst"), placed("/shared/b.rst")];
        assert_eq!(check_inside(&folders, &inside), Ok(()));
        let outside = [placed("/project/a.rst"), placed("/other/b.rst")];
        assert_eq!(
            check_inside(&folders, &outside),
            Err(RenameRefusal::OutsideWorkspace {
                path: PathBuf::from("/other/b.rst")
            })
        );
        assert_eq!(check_inside(&[], &outside), Ok(()));
    }
}
