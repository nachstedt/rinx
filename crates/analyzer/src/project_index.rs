use rinx_ast::{Document, find_named_document};
use rinx_entity::EntitySchema;
use rinx_index::{ProjectIndex, UnprefixedTypes};

use super::document_analysis::{DocumentAnalysis, documents_needing_no_toctree};
use super::duplicate_docnames::collect_duplicate_docname_failures;
use super::element_numbering::assign_element_numbers;
use super::entity_index::{
    collect_entity_diagnostics, collect_schema_mismatches, derive_entity_backlinks,
};
use super::entity_update_apply::apply_entity_updates;
use super::markdown_links::{linked_title_headings, maybe_linked_files};
use super::page_order::collect_page_order;
use super::section_numbering::assign_section_numbers;
use rinx_toctree::expand_toctree;

use std::collections::{BTreeMap, BTreeSet};

/// Analyzes a collection of `Document`s and builds a complete `ProjectIndex`.
///
/// Written as a sequence of named phases rather than one body because the
/// phases have a real order dependency the names should make visible: roots
/// cannot be chosen until every document's toctrees are known, and section
/// numbering and page order cannot start until the roots are chosen.
///
/// `root_doc` is the configured root document, usually without its suffix
/// (`rinx.toml`'s `root_doc`). It falls back to the inferred roots
/// when it names no document that exists, so a project that never configured
/// one keeps building.
#[must_use]
pub fn build_project_index(
    docs: &[Document],
    root_doc: &str,
    schema: &EntitySchema,
) -> ProjectIndex {
    build_project_index_reporting(docs, &IndexSettings::new(root_doc), schema).index
}

/// The site settings the index action reads — every one a project-wide
/// choice about how the documents are put together, not about any one
/// document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexSettings<'a> {
    /// The configured root document, usually without its suffix
    /// (`rinx.toml`'s `root_doc`).
    pub root_doc: &'a str,
    /// How many components of a section number an element's `numfig` number
    /// starts with (`rinx.toml`'s `numfig_secnum_depth`).
    pub numfig_secnum_depth: usize,
    /// Whether to report the documents that could each be the front page when
    /// `root_doc` names none. Not for a folder without a configuration, whose
    /// author has nowhere to write a `root_doc`.
    pub asks_for_root_doc: bool,
    /// The types a reference finds outside its namespace without a prefix, which
    /// decides which names may be defined twice. Nothing where this is `None`.
    pub unprefixed_types: Option<&'a UnprefixedTypes>,
}

impl<'a> IndexSettings<'a> {
    /// The settings of a site that configured only its root document.
    #[must_use]
    pub const fn new(root_doc: &'a str) -> Self {
        Self {
            root_doc,
            numfig_secnum_depth: rinx_index::DEFAULT_NUMFIG_SECNUM_DEPTH,
            asks_for_root_doc: true,
            unprefixed_types: None,
        }
    }
}

/// A built index, plus the problems only a project-wide view could see.
///
/// Mirrors the renderer's `RenderOutput`: the payload, and what the caller
/// should report about it. The diagnostics are *unfiltered* — suppression is
/// the reporter's job, never the detector's.
pub struct ProjectIndexBuild {
    pub index: ProjectIndex,
    pub diagnostics: Vec<super::DocumentDiagnostics>,
    /// What no site can be built from: documents sharing one page. The index
    /// action fails on these and the language server reports them as errors,
    /// both whatever a `.. noqa:` says, which could not keep one page from
    /// overwriting the other.
    pub failures: Vec<super::DocumentDiagnostics>,
    /// The paths Markdown links name that are no document, among which
    /// [`Self::link_files`] chooses.
    pub maybe_files: BTreeSet<String>,
}

impl ProjectIndexBuild {
    /// Records in the index which of the files that Markdown links name the
    /// site serves for download, as `is_served` says of a path from the source
    /// root.
    ///
    /// The index holds no other file, so declaring one that nothing links to
    /// renders no page again.
    pub fn link_files(&mut self, is_served: impl Fn(&str) -> bool) {
        self.index.linked_files = self
            .maybe_files
            .iter()
            .filter(|path| is_served(path))
            .cloned()
            .collect();
    }
}

/// [`build_project_index`], also returning the diagnostics it found.
#[must_use]
pub fn build_project_index_reporting(
    docs: &[Document],
    settings: &IndexSettings<'_>,
    schema: &EntitySchema,
) -> ProjectIndexBuild {
    build_project_index_from_analyses(&analyze_documents(docs), settings, schema)
}

/// Each of `docs`' analysis, by document path.
fn analyze_documents(docs: &[Document]) -> BTreeMap<String, DocumentAnalysis> {
    docs.iter()
        .map(|doc| (doc.path.clone(), DocumentAnalysis::of(doc, None)))
        .collect()
}

/// Folds every document's analysis through the project-wide phases into one
/// index, and the diagnostics only that view reveals.
///
/// The form the language server calls: it keeps one [`DocumentAnalysis`] per
/// workspace document, replaces the one an edit touched, and folds again. The
/// result cannot depend on which documents were analysed when, since the
/// merge does not depend on order (ADR-039) and the map is keyed by path.
#[must_use]
pub fn build_project_index_from_analyses(
    analyses: &BTreeMap<String, DocumentAnalysis>,
    settings: &IndexSettings<'_>,
    schema: &EntitySchema,
) -> ProjectIndexBuild {
    let universe: BTreeSet<String> = analyses.keys().cloned().collect();

    let mut index = merge_document_analyses(analyses);
    index.root_documents = find_root_documents(analyses, &index, settings.root_doc);
    index.section_numbers = assign_section_numbers(&index, &universe);
    // Figure numbers carry the section number they sit under, so they are
    // assigned only once every section has one.
    index.element_numbers = assign_element_numbers(&index, &universe, settings.numfig_secnum_depth);
    index.page_order = collect_page_order(&index, &universe);
    // Applying every collected `.. entity-update::`/`.. needextend::` comes
    // next: it can change an entity's *effective* outgoing edges (never its
    // own record — see `apply_entity_updates`'s own doc comment), and
    // back-links must be derived from those, not from the as-authored ones.
    let update_diagnostics = apply_entity_updates(&mut index, schema);
    // Entity back-links come last among the index phases: they are a function
    // of the merged (and now updated) graph, exactly as page order is a
    // function of the merged toctrees.
    index.entity_backlinks = derive_entity_backlinks(&index, schema);

    index.title_headings = linked_title_headings(analyses);
    index.unprefixed_types = settings.unprefixed_types.cloned().unwrap_or_default();

    let schema_hashes: Vec<(&str, Option<&str>)> = analyses
        .iter()
        .map(|(path, analysis)| (path.as_str(), analysis.entity_schema_hash.as_deref()))
        .collect();

    let mut diagnostics = super::nav_diagnostics::collect_nav_diagnostics(
        analyses,
        &index,
        settings.asks_for_root_doc,
    );
    diagnostics
        .extend(super::duplicate_definitions::collect_duplicate_definition_diagnostics(&index));
    diagnostics.extend(collect_schema_mismatches(&schema_hashes, schema));
    diagnostics.extend(update_diagnostics);
    diagnostics.extend(collect_entity_diagnostics(&index, schema));
    ProjectIndexBuild {
        maybe_files: maybe_linked_files(analyses, &index),
        index,
        diagnostics,
        failures: collect_duplicate_docname_failures(&universe),
    }
}

/// Merges every document's own analysis — targets, titles, outlines, toctrees,
/// glossary terms, equations — into one index. A definition several documents
/// claim is left out and recorded as contested by the merge itself, which is
/// what keeps the result independent of the order documents were analysed in.
///
/// The two accumulated lists are put in document order afterwards for the
/// same reason: each document's general-index entries stay in the order it
/// wrote them, but which document comes first must not depend on how the
/// analyses were collected.
fn merge_document_analyses(analyses: &BTreeMap<String, DocumentAnalysis>) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for analysis in analyses.values() {
        index.merge(analysis.index.clone());
    }
    index
        .genindex_entries
        .sort_by(|left, right| left.doc_path.cmp(&right.doc_path));
    index.genindex_redirects.sort();
    index
}

/// Chooses the documents navigation starts from.
///
/// The configured `root_doc` wins when it names a document that exists, which
/// is the only way to say which of several unreferenced documents is *the*
/// root. Otherwise roots are inferred as every document that no toctree
/// references though one should: a document marked `:orphan:` or included by
/// another has no place in the navigation, so it is a root only where nothing
/// else can be one.
fn find_root_documents(
    analyses: &BTreeMap<String, DocumentAnalysis>,
    index: &ProjectIndex,
    root_doc: &str,
) -> Vec<String> {
    let universe: BTreeSet<String> = analyses.keys().cloned().collect();
    if let Some(configured) = find_named_document(root_doc, |path| universe.get(path).cloned()) {
        return vec![configured];
    }

    let mut referenced: BTreeSet<String> = BTreeSet::new();
    for (owner, toctrees) in &index.toctrees {
        for toctree in toctrees {
            let (targets, _) = expand_toctree(&toctree.toctree, index.written_in(owner), &universe);
            for target in targets {
                // A `self` entry names its own document, which must not make
                // that document a non-root.
                if let rinx_toctree::TocTarget::Document { doc_path, .. } = target
                    && doc_path != *owner
                {
                    referenced.insert(doc_path);
                }
            }
        }
    }

    let unreferenced: Vec<String> = universe.difference(&referenced).cloned().collect();
    let exempt = documents_needing_no_toctree(analyses);
    let (exempt, expected): (Vec<String>, Vec<String>) = unreferenced
        .into_iter()
        .partition(|path| exempt.contains(path.as_str()));
    if expected.is_empty() {
        exempt
    } else {
        expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_of;

    #[test]
    fn test_link_files_records_the_files_served_among_those_named() {
        // Given
        let link = |path: &str| {
            rinx_ast::InlineNode::MarkdownLink(Box::new(rinx_ast::MarkdownLink {
                text: Vec::new(),
                target: rinx_ast::MarkdownTarget::Path(rinx_ast::FragmentedPath::new(path)),
                title: None,
                span: None,
                classes: Vec::new(),
            }))
        };
        let text = vec![link("a.md"), link("b.txt"), link("c.txt")];
        let docs = [Document::new(
            "a.md".to_string(),
            vec![rinx_ast::Node::paragraph(text)],
        )];
        let settings = IndexSettings::new("index");
        let mut build = build_project_index_reporting(&docs, &settings, &EntitySchema::empty());

        // When
        build.link_files(|path| path != "c.txt");

        // Then
        assert_eq!(build.index.linked_files, ["b.txt".to_string()].into());
    }

    #[test]
    fn test_an_index_without_markdown_links_has_no_title_headings() {
        // Given
        let heading = rinx_ast::Node::Heading {
            slug: None,
            name: None,
            level: 1,
            text: vec![rinx_ast::InlineNode::Text("Title".to_string())],
            block: None,
            classes: Vec::new(),
        };
        let docs = [Document::new("a.rst".to_string(), vec![heading])];

        // When
        let index = build_project_index(&docs, "a", &EntitySchema::empty());

        // Then
        assert!(index.title_headings.is_empty());
    }

    #[test]
    fn test_find_root_documents_prefers_the_configured_root() {
        // Given — two documents neither of which references the other, so
        // inference alone cannot say which is the root.
        let docs = vec![
            Document::new("index.rst".to_string(), vec![]),
            Document::new("stray.rst".to_string(), vec![]),
        ];
        let analyses = analyze_documents(&docs);
        let index = merge_document_analyses(&analyses);

        // When
        let roots = find_root_documents(&analyses, &index, "index");

        // Then
        assert_eq!(roots, vec!["index.rst"]);
    }

    #[test]
    fn test_find_root_documents_accepts_a_configured_root_with_an_extension() {
        // Given
        let docs = vec![Document::new("index.rst".to_string(), vec![])];
        let analyses = analyze_documents(&docs);
        let index = merge_document_analyses(&analyses);

        // When
        let roots = find_root_documents(&analyses, &index, "index.rst");

        // Then
        assert_eq!(roots, vec!["index.rst"]);
    }

    #[test]
    fn test_find_root_documents_finds_a_root_in_markdown() {
        // Given
        let docs = vec![
            Document::new("index.md".to_string(), vec![]),
            Document::new("stray.rst".to_string(), vec![]),
        ];
        let analyses = analyze_documents(&docs);
        let index = merge_document_analyses(&analyses);

        // When
        let roots = find_root_documents(&analyses, &index, "index");

        // Then
        assert_eq!(roots, vec!["index.md"]);
    }

    #[test]
    fn test_build_project_index_fails_on_two_documents_of_one_name() {
        // Given
        let docs = vec![
            Document::new("index.md".to_string(), vec![]),
            Document::new("index.rst".to_string(), vec![]),
        ];

        // When
        let build = build_project_index_reporting(
            &docs,
            &IndexSettings::new("index"),
            &EntitySchema::empty(),
        );

        // Then
        let blamed: Vec<&str> = build
            .failures
            .iter()
            .map(|reported| reported.source_path.as_str())
            .collect();
        assert_eq!(blamed, ["index.md", "index.rst"]);
    }

    #[test]
    fn test_find_root_documents_falls_back_to_inference_for_an_unknown_root() {
        // Given — a project whose configured root does not exist keeps
        // building rather than losing its navigation entirely.
        let docs = vec![
            Document::new(
                "start.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree_of(&["child"])))],
            ),
            Document::new("child.rst".to_string(), vec![]),
        ];
        let analyses = analyze_documents(&docs);
        let index = merge_document_analyses(&analyses);

        // When
        let roots = find_root_documents(&analyses, &index, "nonexistent");

        // Then — `child` is referenced, so only `start` is inferred a root.
        assert_eq!(roots, vec!["start.rst"]);
    }

    #[test]
    fn test_find_root_documents_does_not_treat_a_self_entry_as_a_reference() {
        // Given — a root listing itself with `self` is still a root.
        let mut toctree = toctree_of(&["child"]);
        toctree.entries.push(rinx_ast::TocEntry::SelfRef {
            title: None,
            span: None,
        });
        let docs = vec![
            Document::new(
                "start.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree))],
            ),
            Document::new("child.rst".to_string(), vec![]),
        ];
        let analyses = analyze_documents(&docs);
        let index = merge_document_analyses(&analyses);

        // When
        let roots = find_root_documents(&analyses, &index, "nonexistent");

        // Then
        assert_eq!(roots, vec!["start.rst"]);
    }

    #[test]
    fn test_merge_document_analyses_records_each_document_toctrees() {
        // Given
        let docs = vec![Document::new(
            "index.rst".to_string(),
            vec![Node::directive(Directive::Toctree(toctree_of(&["child"])))],
        )];

        // When
        let index = merge_document_analyses(&analyze_documents(&docs));

        // Then — the graph is stored unexpanded, per toctree.
        assert_eq!(index.toctrees["index.rst"].len(), 1);
        assert_eq!(index.toctrees["index.rst"][0].toctree.entries.len(), 1);
    }

    #[test]
    fn test_build_project_index_registers_a_toctree_name_as_a_target() {
        // Given — `:name:` makes the toctree itself referenceable.
        let mut toctree = toctree_of(&["child"]);
        toctree.options.name = Some(rinx_ast::TargetName::new("main-toc").into());
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree))],
            ),
            Document::new("child.rst".to_string(), vec![]),
        ];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then
        assert_eq!(
            names_of(&index)
                .targets
                .get(&rinx_ast::TargetName::new("main-toc")),
            Some(&"index.rst".to_string())
        );
    }

    /// A toctree of plain document entries, the shape every test here needs.
    /// Entry spans are irrelevant to these tests, so they are left unset
    /// rather than invented.
    fn toctree_of(docnames: &[&str]) -> rinx_ast::Toctree {
        rinx_ast::Toctree {
            entries: docnames
                .iter()
                .map(|docname| rinx_ast::TocEntry::Document {
                    title: None,
                    docname: (*docname).to_string(),
                    span: None,
                })
                .collect(),
            options: rinx_ast::ToctreeOptions::default(),
        }
    }
    use rinx_ast::{Directive, Node};

    // The nesting, cycle-breaking and shared-branch cases this module used to
    // assert on a pre-flattened `nav_tree` now belong to the two phases that
    // actually walk the graph: `page_order` (reading order) and the renderer's
    // `nav::expand` (display). Both test them directly. What stays here is the
    // integration: that `build_project_index` wires the phases together.

    #[test]
    fn test_build_project_index_records_the_graph_and_reading_order() {
        // Given — index → guide → setup.
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree_of(&["guide"])))],
            ),
            Document::new(
                "guide.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree_of(&["setup"])))],
            ),
            Document::new("setup.rst".to_string(), vec![]),
        ];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then
        assert_eq!(index.root_documents, vec!["index.rst"]);
        assert_eq!(
            index.page_order,
            vec!["index.rst", "guide.rst", "setup.rst"]
        );
        assert!(index.toctrees.contains_key("index.rst"));
        assert!(index.toctrees.contains_key("guide.rst"));
    }

    #[test]
    fn test_build_project_index_numbers_a_numbered_toctree() {
        // Given
        let mut toctree = toctree_of(&["guide"]);
        toctree.options.numbered = Some(rinx_ast::NumberedDepth::Unlimited);
        let guide_title = Node::Heading {
            level: 1,
            text: vec![rinx_ast::InlineNode::Text("Guide".to_string())],
            slug: None,
            name: None,
            block: None,
            classes: Vec::new(),
        };
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree))],
            ),
            Document::new("guide.rst".to_string(), vec![guide_title]),
        ];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then
        assert_eq!(
            index.section_numbers["guide.rst"].document(),
            Some([1].as_slice())
        );
    }

    #[test]
    fn test_build_project_index_leaves_an_orphan_out_of_the_reading_order() {
        // Given — `orphan` is in the project but no toctree names it.
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree_of(&["guide"])))],
            ),
            Document::new("guide.rst".to_string(), vec![]),
            Document::new("orphan.rst".to_string(), vec![]),
        ];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then — it gets no prev/next rather than an arbitrary position.
        assert_eq!(index.page_order, vec!["index.rst", "guide.rst"]);
    }

    /// The index of a site whose `root_doc` names no document: a front page
    /// `docs/index.rst` that lists a guide, and `others`.
    fn index_with_inferred_root(others: Vec<Document>) -> ProjectIndex {
        let mut docs = vec![
            Document::new(
                "docs/index.rst".to_string(),
                vec![Node::directive(Directive::Toctree(toctree_of(&["guide"])))],
            ),
            Document::new("docs/guide.rst".to_string(), vec![]),
        ];
        docs.extend(others);
        build_project_index(&docs, "index", &EntitySchema::empty())
    }

    /// `doc` with `:orphan:` at its top.
    fn marked_orphan(mut doc: Document) -> Document {
        doc.metadata.insert("orphan".to_string(), String::new());
        doc
    }

    #[test]
    fn test_build_project_index_does_not_infer_a_root_from_an_orphan() {
        // Given — an orphan sorted before the front page, with a list of its own.
        let orphan = marked_orphan(Document::new(
            "docs/a.rst".to_string(),
            vec![Node::directive(Directive::Toctree(toctree_of(&["child"])))],
        ));
        let child = Document::new("docs/child.rst".to_string(), vec![]);

        // When
        let index = index_with_inferred_root(vec![orphan, child]);

        // Then
        assert_eq!(index.root_documents, ["docs/index.rst"]);
        assert_eq!(index.page_order, ["docs/index.rst", "docs/guide.rst"]);
    }

    #[test]
    fn test_build_project_index_does_not_infer_a_root_from_an_included_document() {
        // Given
        let part = Document::new("docs/a.rst".to_string(), vec![]);
        let mut including = marked_orphan(Document::new("docs/b.rst".to_string(), vec![]));
        including.source_files = vec!["docs/a.rst".to_string()];

        // When
        let index = index_with_inferred_root(vec![part, including]);

        // Then
        assert_eq!(index.root_documents, ["docs/index.rst"]);
        assert_eq!(index.page_order, ["docs/index.rst", "docs/guide.rst"]);
    }

    #[test]
    fn test_build_project_index_infers_a_root_from_an_orphan_if_nothing_else_can_be_one() {
        // Given
        let docs = [marked_orphan(Document::new(
            "start.rst".to_string(),
            vec![],
        ))];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then
        assert_eq!(index.root_documents, ["start.rst"]);
    }

    #[test]
    fn test_build_project_index_returns_default_for_multiple_documents() {
        // Given
        let docs = vec![
            Document::new("test1.rst".to_string(), vec![]),
            Document::new("test2.rst".to_string(), vec![]),
        ];

        // When
        let index = build_project_index(&docs, "index", &EntitySchema::empty());

        // Then
        let _ = format!("{index:?}");
    }

    /// A document at `path` holding a label, a glossary term and a Python
    /// class, each named `name`, after a heading.
    fn defining(path: &str, name: &str) -> Document {
        use rinx_ast::{
            DescriptionFlags, Directive, DomainObjectBody, GlossaryEntry, GlossaryTerm, InlineNode,
            Node, NonEmptyVector, TargetName,
        };
        Document::new(
            path.to_string(),
            vec![
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 1,
                    text: vec![InlineNode::Text(path.to_string())],
                    block: None,
                    classes: Vec::new(),
                },
                Node::Target {
                    name: TargetName::new(name).into(),
                    destination: None,
                    block: None,
                },
                Node::directive(Directive::Glossary {
                    entries: vec![GlossaryEntry {
                        terms: vec![GlossaryTerm::unplaced(name)],
                        definition: Vec::new(),
                    }],
                    sorted: false,
                }),
                Node::directive(Directive::DomainObject {
                    object: DomainObjectBody::PyClass {
                        flags: DescriptionFlags::default(),
                        module: None,
                        signatures: NonEmptyVector::single(name.to_string()),
                        is_final: false,
                        body: Vec::new(),
                    },
                }),
            ],
        )
    }

    /// The index `docs` build, as JSON, and its diagnostics as sorted
    /// `(document, code, message)` triples.
    fn build(docs: &[Document]) -> (String, Vec<(String, String, String)>) {
        let build =
            build_project_index_reporting(docs, &IndexSettings::new("a"), &EntitySchema::empty());
        let mut diagnostics: Vec<(String, String, String)> = build
            .diagnostics
            .iter()
            .flat_map(|group| {
                group.diagnostics.iter().map(|diagnostic| {
                    (
                        group.source_path.clone(),
                        diagnostic.code.as_str().to_string(),
                        diagnostic.message.clone(),
                    )
                })
            })
            .collect();
        diagnostics.sort();
        (
            serde_json::to_string(&build.index).expect("serializes"),
            diagnostics,
        )
    }

    #[test]
    fn test_build_project_index_does_not_depend_on_the_order_of_documents() {
        // Given — `shared` defined by two documents, `own` by one.
        let documents = [("a.rst", "shared"), ("b.rst", "shared"), ("c.rst", "own")];
        let orders: Vec<Vec<Document>> = [[0, 1, 2], [1, 0, 2], [2, 1, 0], [1, 2, 0]]
            .iter()
            .map(|order| {
                order
                    .iter()
                    .map(|&i| defining(documents[i].0, documents[i].1))
                    .collect()
            })
            .collect();

        // When
        let builds: Vec<_> = orders.iter().map(|docs| build(docs)).collect();

        // Then — byte-identical indexes and the same warnings, every time.
        for other in &builds[1..] {
            assert_eq!(other, &builds[0]);
        }
        let duplicates: Vec<_> = builds[0]
            .1
            .iter()
            .filter(|(_, code, _)| code.contains("duplicate"))
            .map(|(doc, code, _)| (doc.as_str(), code.as_str()))
            .collect();
        assert_eq!(
            duplicates,
            [
                ("a.rst", "glossary.duplicate-term"),
                ("a.rst", "object.duplicate-description"),
                ("a.rst", "target.duplicate-name"),
                ("b.rst", "glossary.duplicate-term"),
                ("b.rst", "object.duplicate-description"),
                ("b.rst", "target.duplicate-name"),
            ]
        );
    }
}
