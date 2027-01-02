//! Where a project's documents use each of its definitions: the reverse of
//! going to a definition, what "find all references" lists.
//!
//! A use's target is a question of the whole project — a label two documents
//! define leads nowhere, a domain role searches every scope — so a document's
//! analysis records only what it *wrote* ([`DocumentUses`]), and each is
//! resolved against the project's current fold through
//! `rinx_renderer::UseResolver`, as rendering the page would resolve it. A
//! use the page would draw broken is no use of anything.
//!
//! Resolving every use of a project takes a while, so the project caches
//! what each document's uses resolved to until its fold changes, or that
//! document's analysis does. Like the definition sites, none of this is ever
//! part of the project index (`docs/decisions/045-definition-spans.md`).

use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use rinx_ast::{
    Directive, Document, EntityId, FieldMutationMode, HtmlLink, InlineNode, ListedId, Node,
    Position, SourceFormat, SourceMap, Span, TargetName, walk_nodes,
};
use rinx_entity::EntitySchema;
use rinx_index::{DefinitionKey, ProjectIndex};
use rinx_renderer::config::SiteConfig;
use rinx_renderer::{Destination, ReferenceTarget, UseResolver, WrittenUse, written_uses};

use crate::diagnostics::{RST_EPILOG, RST_PROLOG};
use crate::preview_link::{PageHref, resolve_page_href};

/// What one document wrote that uses a definition of the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentUses {
    /// Its cross-references and `.. toctree::` entries.
    written: Vec<WrittenUse>,
    /// The entity ids its relation options name.
    relations: Vec<RelationUse>,
    /// The ids `.. entity-update::` arguments name, each with exactly its
    /// characters.
    updated: Vec<(EntityId, Span)>,
    /// The links its raw HTML writes, which lead where their addresses say.
    html_links: Vec<HtmlLink>,
    /// The files its spans name by [`rinx_ast::FileId`], as the parse
    /// recorded them.
    files: Vec<String>,
}

/// The ids one relation option line names: an entity's own, or one an
/// `.. entity-update::` changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RelationUse {
    /// The option's name, its `+`/`-` stripped.
    field: String,
    /// Each with exactly its characters, where they stand together.
    ids: Vec<(EntityId, Option<Span>)>,
    /// The option's line.
    span: Span,
    /// Whether an `.. entity-update::` wrote it, which names a field the
    /// schema may not declare a relation.
    update: bool,
}

impl DocumentUses {
    /// What `document` wrote, its names' characters found in the
    /// `source_map` its parse left beside it.
    #[must_use]
    pub fn of(document: &Document, source_map: &SourceMap) -> Self {
        Self {
            written: written_uses(document, source_map),
            relations: relation_uses(document, source_map),
            updated: updated_ids(document, source_map),
            html_links: source_map.html_links.clone(),
            files: document.source_files.clone(),
        }
    }
}

/// Every relation option written in `document` with a span, its ids where
/// `source_map` knows their characters.
fn relation_uses(document: &Document, source_map: &SourceMap) -> Vec<RelationUse> {
    let mut uses = Vec::new();
    walk_nodes(&document.nodes, &mut |node| match node {
        Node::Directive {
            directive: Directive::Entity(entity),
            ..
        } => {
            uses.extend(entity.relations.iter().filter_map(|(field, ids)| {
                let span = *entity.relation_spans.get(field)?;
                Some(RelationUse {
                    field: field.clone(),
                    ids: placed_ids(ids.iter().cloned(), source_map.listed_ids(span)),
                    span,
                    update: false,
                })
            }));
        }
        Node::Directive {
            directive: Directive::EntityUpdate(update),
            ..
        } => {
            uses.extend(update.fields.iter().filter_map(|mutation| {
                let (FieldMutationMode::Set(value)
                | FieldMutationMode::Append(value)
                | FieldMutationMode::Remove(value)) = &mutation.mode
                else {
                    return None;
                };
                let span = mutation.span?;
                let ids = value.split(',');
                let ids = ids.filter_map(|id| EntityId::new(id.trim()).ok());
                Some(RelationUse {
                    field: mutation.field.clone(),
                    ids: placed_ids(ids, source_map.listed_ids(span)),
                    span,
                    update: true,
                })
            }));
        }
        _ => {}
    });
    uses
}

/// Each of `ids` with its characters among the `listed`: the first of an id
/// written twice with those of the first.
fn placed_ids(
    ids: impl Iterator<Item = EntityId>,
    listed: &[ListedId],
) -> Vec<(EntityId, Option<Span>)> {
    let mut listed: Vec<&ListedId> = listed.iter().collect();
    ids.map(|id| {
        let found = listed.iter().position(|listed| listed.id == id);
        let span = found.and_then(|found| listed.remove(found).span);
        (id, span)
    })
    .collect()
}

/// Every `.. entity-update::` argument written in `document` that reads as
/// an id, where `source_map` knows its characters.
fn updated_ids(document: &Document, source_map: &SourceMap) -> Vec<(EntityId, Span)> {
    let mut updated = Vec::new();
    walk_nodes(&document.nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::EntityUpdate(update),
            ..
        } = node
            && let Some(id) = &update.target.candidate_id
            && let Some(span) = id.id().and_then(|name| source_map.name_span(name))
        {
            updated.push((id.value().clone(), span));
        }
    });
    updated
}

/// What a use leads to: a definition of the document `doc_path`, or the
/// document itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UseTarget {
    pub doc_path: String,
    /// `None` for the document itself, as a `:doc:` or a toctree entry
    /// names it.
    pub definition: Option<DefinitionKey>,
}

impl UseTarget {
    /// What `target` is, when it is in a document of this project — `None`
    /// for another site's page or a page the build writes.
    #[must_use]
    pub fn of(target: &ReferenceTarget) -> Option<Self> {
        let Destination::Document { doc_path, .. } = &target.destination else {
            return None;
        };
        // A label that is an entity's names the entity, as every other
        // reference to it does: one definition, whichever way it is named.
        let definition = match &target.entity {
            Some(id) => Some(DefinitionKey::Entity(id.clone())),
            None => target.definition.clone(),
        };
        Some(Self {
            doc_path: doc_path.clone(),
            definition,
        })
    }
}

/// Where one use was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseSite {
    /// The file: the using document's, or an `.. include::`d fragment's —
    /// `None` for a `conf.py` project's prolog or epilog, which no file holds.
    pub path: Option<PathBuf>,
    /// The use's first character.
    pub start: Position,
    /// Just past its last character.
    pub end: Position,
    /// How it was written, which says where in it the name stands.
    pub form: UseForm,
}

/// How a use was written, which says where within it the name it uses
/// stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UseForm {
    /// A role, `` :ref:`Title <install>` ``: the target inside its
    /// backquotes, after any explicit title.
    Role,
    /// A `.. toctree::` entry, which names a document.
    TocEntry,
    /// A named reference written as the name it holds, which reaches the
    /// definition directly when that is the definition's name, and through
    /// the aliases its page writes otherwise.
    Named(TargetName),
    /// An anonymous reference, `` `text`__ ``, which writes no name: its
    /// target's alias, a use of its own, does.
    Anonymous,
    /// Exactly one id among those a relation option lists.
    ListedId,
    /// An id a relation option lists written with an escape of YAML, whose span
    /// is that of the whole option.
    EscapedId,
    /// Exactly the name: an `.. entity-update::`'s argument.
    Name,
    /// A link of Markdown, whose destination ends in the name.
    Link(Option<LinkDestination>),
}

/// Where the destination of a link is written: in the link, or in the link
/// definition that it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkDestination {
    pub path: PathBuf,
    pub start: Position,
    pub end: Position,
}

impl UseForm {
    /// How `written` was written, `file_of` giving the file a span is in.
    fn of(written: &WrittenUse, file_of: impl Fn(Span) -> Option<PathBuf>) -> Self {
        match written {
            WrittenUse::Reference {
                node: InlineNode::MarkdownLink(_),
                destination,
                ..
            } => Self::Link(destination.and_then(|span| {
                Some(LinkDestination {
                    path: file_of(span)?,
                    start: span.start,
                    end: span.end,
                })
            })),
            WrittenUse::Reference { .. } => Self::Role,
            WrittenUse::TocEntry { .. } => Self::TocEntry,
            WrittenUse::NamedReference { chain, .. } => Self::Named(chain.first().clone()),
            WrittenUse::AnonymousReference { .. } => Self::Anonymous,
        }
    }
}

/// Everything one project's documents are resolved against.
pub(super) struct Resolution<'a> {
    pub index: &'a ProjectIndex,
    pub config: &'a SiteConfig,
    pub schema: &'a EntitySchema,
    pub source_root: &'a Path,
}

/// One use of a document, and everything it leads to: nothing for a broken
/// one, and every document of a `:glob:` entry.
pub(super) struct Lead {
    pub span: Span,
    form: UseForm,
    pub targets: Vec<ReferenceTarget>,
}

/// Where each use of `uses`, which the document `doc_path`, the file at `path`,
/// wrote, leads against `resolution`: as many as were written, in their order.
pub(super) fn leads(
    doc_path: &str,
    path: &Path,
    uses: &DocumentUses,
    resolution: &Resolution<'_>,
) -> Vec<Lead> {
    let resolver = UseResolver::new(
        doc_path,
        resolution.index,
        resolution.config,
        resolution.schema,
    );
    let file_of = |span| span_file(span, path, uses, resolution.source_root);
    let entity = |id: &EntityId| {
        let record = resolution.index.entities.get(id)?;
        Some(ReferenceTarget {
            title: id.as_str().to_string(),
            destination: Destination::Document {
                doc_path: record.doc_path.clone(),
                anchor: None,
            },
            entity: Some(id.clone()),
            definition: Some(DefinitionKey::Entity(id.clone())),
        })
    };
    let written = uses.written.iter().map(|written| Lead {
        span: written.span(),
        form: UseForm::of(written, file_of),
        targets: resolver.targets(written),
    });
    let is_relation = |relation: &&RelationUse| {
        !relation.update || resolution.schema.relation(&relation.field).is_some()
    };
    let related = uses.relations.iter().filter(is_relation);
    let related = related.flat_map(|relation| {
        relation.ids.iter().map(|(id, span)| Lead {
            span: span.unwrap_or(relation.span),
            form: span.map_or(UseForm::EscapedId, |_| UseForm::ListedId),
            targets: entity(id).into_iter().collect(),
        })
    });
    // An argument naming an existing entity updates that entity, whatever
    // its filter reading would match — as the build applies it.
    let updated = uses.updated.iter().map(|(id, span)| Lead {
        span: *span,
        form: UseForm::Name,
        targets: entity(id).into_iter().collect(),
    });
    written.chain(related).chain(updated).collect()
}

/// What each use the document `doc_path`, the file at `path`, wrote leads
/// to, against `resolution` — every target of a `:glob:` entry, and none of
/// a broken reference.
pub(super) fn resolve_uses(
    doc_path: &str,
    path: &Path,
    uses: &DocumentUses,
    resolution: &Resolution<'_>,
) -> Vec<(UseTarget, UseSite)> {
    let mut found = Vec::new();
    for lead in leads(doc_path, path, uses, resolution) {
        let path = match span_path(lead.span, path, uses, resolution.source_root) {
            SpanFile::File(path) => Some(path),
            SpanFile::Setting => None,
            SpanFile::Unlisted => continue,
        };
        let site = UseSite {
            path,
            start: lead.span.start,
            end: lead.span.end,
            form: lead.form,
        };
        let targets = lead.targets.iter().filter_map(UseTarget::of);
        found.extend(targets.map(|target| (target, site.clone())));
    }
    found
}

/// The first link of the raw HTML of the document `doc_path`, the file at
/// `path`, that leads to `fragment` on the page of the document `target`: the
/// file it is in, unless none holds it, and where it starts there.
pub(super) fn html_link_to(
    doc_path: &str,
    path: &Path,
    uses: &DocumentUses,
    source_root: &Path,
    (target, fragment): (&str, &str),
) -> Option<(Option<PathBuf>, Position)> {
    let leads_there = |href: &str| {
        // A browser drops the blanks around an address.
        let (is_on_target, written) = match resolve_site_href(doc_path, href.trim()) {
            Some(PageHref::SamePage { fragment }) => (doc_path == target, fragment),
            Some(PageHref::Document { docname, fragment }) => {
                (docname == SourceFormat::docname(target), fragment)
            }
            Some(PageHref::Download { .. }) | None => return false,
        };
        is_on_target && written.is_some_and(|written| is_fragment(&written, fragment))
    };
    uses.html_links
        .iter()
        .filter(|link| leads_there(&link.href))
        .find_map(|link| {
            let path = match span_path(link.span, path, uses, source_root) {
                SpanFile::File(path) => Some(path),
                SpanFile::Setting => None,
                SpanFile::Unlisted => return None,
            };
            Some((path, link.span.start))
        })
}

/// Where `href`, written on the page of `doc_path`, leads in a site served
/// from its root: [`resolve_page_href`], which also takes a path from the
/// root and a folder, answered with its `index.html`.
fn resolve_site_href(doc_path: &str, href: &str) -> Option<PageHref> {
    let (address, rest) = href.split_at(href.find(['?', '#']).unwrap_or(href.len()));
    let (from, address) = match address.strip_prefix('/') {
        Some(rooted) if !rooted.starts_with('/') => ("", rooted),
        _ => (doc_path, address),
    };
    let is_folder = href.starts_with('/') && address.is_empty() || address.ends_with('/');
    let index = if is_folder { "index.html" } else { "" };
    resolve_page_href(from, &format!("{address}{index}{rest}"))
}

/// Whether a browser takes the fragment `written` for the id `id`: as it is,
/// or with what is percent-encoded in it decoded.
fn is_fragment(written: &str, id: &str) -> bool {
    written == id || percent_decode_str(written).decode_utf8_lossy() == id
}

/// The file `span` of the document at `path` is in, unless none has it.
pub(super) fn span_file(
    span: Span,
    path: &Path,
    uses: &DocumentUses,
    source_root: &Path,
) -> Option<PathBuf> {
    match span_path(span, path, uses, source_root) {
        SpanFile::File(path) => Some(path),
        SpanFile::Setting | SpanFile::Unlisted => None,
    }
}

/// Which file a span counts its lines in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SpanFile {
    /// The document's own file, or an `.. include::`d fragment's.
    File(PathBuf),
    /// A `conf.py` project's prolog or epilog, which no file holds.
    Setting,
    /// A file id the document does not list.
    Unlisted,
}

/// The file `span` counts lines in: `path`, the document's own, or the
/// fragment its file id names.
fn span_path(span: Span, path: &Path, uses: &DocumentUses, source_root: &Path) -> SpanFile {
    let Some(file) = span.file else {
        return SpanFile::File(path.to_path_buf());
    };
    match uses.files.get(file.index()) {
        None => SpanFile::Unlisted,
        Some(name) if name == RST_PROLOG || name == RST_EPILOG => SpanFile::Setting,
        // The server's loader names a fragment by its absolute path, which
        // joining keeps as it is.
        Some(name) => SpanFile::File(source_root.join(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;
    use rinx_ast::{FileId, TargetName};

    fn id(text: &str) -> EntityId {
        EntityId::new(text).unwrap()
    }

    fn label(doc_path: &str, name: &str) -> UseTarget {
        UseTarget {
            doc_path: doc_path.to_string(),
            definition: Some(DefinitionKey::Label(TargetName::new(name))),
        }
    }

    /// An index holding the label `install` in `setup.rst`.
    fn index() -> ProjectIndex {
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "setup.rst".to_string());
        index
    }

    /// What `document` uses, resolved against `index` as the file
    /// `/project/index.rst`.
    fn resolved(document: &Document, index: &ProjectIndex) -> Vec<(UseTarget, UseSite)> {
        let config = SiteConfig::default();
        let resolution = Resolution {
            index,
            config: &config,
            schema: EntitySchema::empty_ref(),
            source_root: Path::new("/project"),
        };
        resolve_uses(
            "index.rst",
            Path::new("/project/index.rst"),
            &DocumentUses::of(document, &SourceMap::default()),
            &resolution,
        )
    }

    #[test]
    fn test_resolve_uses_leads_each_reference_to_its_definition() {
        // Given
        let document = rinx_parser::parse(
            "index.rst",
            "See :ref:`install`.\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;

        // When
        let uses = resolved(&document, &index());

        // Then
        assert_eq!(
            uses,
            vec![(
                label("setup.rst", "install"),
                UseSite {
                    path: Some(PathBuf::from("/project/index.rst")),
                    start: Position::new(1, 5),
                    end: Position::new(1, 19),
                    form: UseForm::Role,
                }
            )]
        );
    }

    #[test]
    fn test_resolve_uses_drops_a_broken_reference() {
        // Given
        let document = rinx_parser::parse(
            "index.rst",
            "See :ref:`ghost`.\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;

        // When / Then
        assert!(resolved(&document, &index()).is_empty());
    }

    #[test]
    fn test_resolve_uses_leads_a_toctree_entry_to_the_document_itself() {
        // Given
        let mut index = index();
        index
            .document_titles
            .insert("setup.rst".to_string(), "Setup".to_string());
        let document = rinx_parser::parse(
            "index.rst",
            ".. toctree::\n\n   setup\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;

        // When
        let uses = resolved(&document, &index);

        // Then
        assert_eq!(
            uses.iter().map(|(target, _)| target).collect::<Vec<_>>(),
            vec![&UseTarget {
                doc_path: "setup.rst".to_string(),
                definition: None,
            }]
        );
    }

    #[test]
    fn test_resolve_uses_places_a_use_in_the_fragment_it_was_written_in() {
        // Given — the reference's span counts lines in `part.rst`
        let mut document = rinx_parser::parse(
            "index.rst",
            "See :ref:`install`.\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;
        let file = document.intern_source_file("/project/part.rst".to_string());
        let Node::Paragraph {
            content: inlines, ..
        } = &mut document.nodes[0]
        else {
            unreachable!()
        };
        let span = inlines[1].span().unwrap();
        inlines[1] = inlines[1]
            .clone()
            .with_span(Some(span.with_file(Some(file))));

        // When
        let uses = resolved(&document, &index());

        // Then
        assert_eq!(uses[0].1.path, Some(PathBuf::from("/project/part.rst")));
    }

    #[test]
    fn test_span_path_is_a_setting_for_a_prolog_no_file_holds() {
        // Given
        let uses = DocumentUses {
            files: vec![RST_PROLOG.to_string()],
            ..DocumentUses::default()
        };
        let span =
            Span::new(Position::new(1, 1), Position::new(1, 5)).with_file(Some(FileId::new(0)));

        // When / Then
        assert_eq!(
            span_path(
                span,
                Path::new("/project/a.rst"),
                &uses,
                Path::new("/project")
            ),
            SpanFile::Setting
        );
    }

    #[test]
    fn test_relation_uses_records_each_entity_s_relation_lines() {
        // Given
        let mut entity = rinx_ast::EntityBody {
            type_name: "req".to_string(),
            id: id("REQ_2").into(),
            attributes: std::collections::BTreeMap::new(),
            relations: std::collections::BTreeMap::from([("links".to_string(), vec![id("REQ_1")])]),
            sections: Vec::new(),
            span: None,
            relation_spans: std::collections::BTreeMap::new(),
        };
        entity.relation_spans.insert(
            "links".to_string(),
            Span::new(Position::new(3, 4), Position::new(3, 18)),
        );
        let document = Document::new(
            "index.rst".to_string(),
            vec![Node::directive(Directive::Entity(Box::new(entity)))],
        );

        let written = Span::new(Position::new(3, 13), Position::new(3, 18));
        let mut map = SourceMap::default();
        map.record_listed_ids(
            Span::new(Position::new(3, 4), Position::new(3, 18)),
            vec![ListedId {
                id: id("REQ_1"),
                span: Some(written),
            }],
        );

        // When
        let uses = relation_uses(&document, &map);

        // Then
        assert_eq!(
            uses,
            vec![RelationUse {
                field: "links".to_string(),
                ids: vec![(id("REQ_1"), Some(written))],
                span: Span::new(Position::new(3, 4), Position::new(3, 18)),
                update: false,
            }]
        );
    }

    #[test]
    fn test_placed_ids_takes_the_places_of_an_id_written_twice_in_order() {
        // Given
        let at = |column| Span::new(Position::new(1, column), Position::new(1, column + 1));
        let listed = |name: &str, column| ListedId {
            id: id(name),
            span: Some(at(column)),
        };
        let listed = [listed("A", 1), listed("B", 4), listed("A", 7)];

        // When
        let placed = placed_ids(["A", "A", "B", "C"].map(id).into_iter(), &listed);

        // Then
        let columns: Vec<_> = placed.into_iter().map(|(_, span)| span).collect();
        assert_eq!(columns, [Some(at(1)), Some(at(7)), Some(at(4)), None]);
    }

    #[test]
    fn test_updated_ids_are_the_placed_id_arguments_of_updates() {
        // Given — an id argument placed by the parser, one built unplaced,
        // and a filter, which names no id
        let span = Span::new(Position::new(1, 20), Position::new(1, 23));
        let mut map = SourceMap::default();
        let written = map.record_name(span);
        let update = |target: rinx_ast::UpdateTarget| {
            Node::directive(Directive::EntityUpdate(Box::new(
                rinx_ast::EntityUpdate::new(rinx_ast::EntityUpdateSource::EntityUpdate, target),
            )))
        };
        let read = |raw: &str| rinx_ast::UpdateTarget::read(raw).expect("a target");
        let document = Document::new(
            "index.rst".to_string(),
            vec![
                update(read("S_1").named_as(Some(written))),
                update(read("S_2")),
                update(read("status == 'open'").named_as(Some(written))),
            ],
        );

        // When / Then
        assert_eq!(updated_ids(&document, &map), vec![(id("S_1"), span)]);
    }

    #[test]
    fn test_relation_uses_reads_the_ids_an_update_sets_appends_or_removes() {
        // Given — `+links: A_1, B_2` and `-tags:`, which names no id
        let line = |n| Span::new(Position::new(n, 4), Position::new(n, 20));
        let mut update = rinx_ast::EntityUpdate::new(
            rinx_ast::EntityUpdateSource::EntityUpdate,
            rinx_ast::UpdateTarget {
                candidate_id: Some(id("S_1").into()),
                filter: None,
                raw: "S_1".to_string(),
            },
        );
        update.fields = vec![
            rinx_ast::FieldMutation {
                field: "links".to_string(),
                mode: FieldMutationMode::Append("A_1, B_2".to_string()),
                span: Some(line(2)),
            },
            rinx_ast::FieldMutation {
                field: "tags".to_string(),
                mode: FieldMutationMode::Clear,
                span: Some(line(3)),
            },
        ];
        let document = Document::new(
            "index.rst".to_string(),
            vec![Node::directive(Directive::EntityUpdate(Box::new(update)))],
        );

        // When
        let uses = relation_uses(&document, &SourceMap::default());

        // Then
        assert_eq!(
            uses,
            vec![RelationUse {
                field: "links".to_string(),
                ids: vec![(id("A_1"), None), (id("B_2"), None)],
                span: line(2),
                update: true,
            }]
        );
    }

    #[test]
    fn test_use_target_of_is_none_for_a_target_in_no_document() {
        // Given
        let external = ReferenceTarget {
            title: "dict".to_string(),
            destination: Destination::External {
                url: "https://example.org/dict".to_string(),
                site: "(in Python)".to_string(),
            },
            entity: None,
            definition: None,
        };

        // When / Then
        assert_eq!(UseTarget::of(&external), None);
    }
}
