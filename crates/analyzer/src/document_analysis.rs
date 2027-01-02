//! One document's contribution to the project index, kept apart from the
//! document itself.
//!
//! The project-wide phases of [`crate::build_project_index_from_analyses`]
//! never need a whole AST: they need what [`crate::analyze`] extracts, plus
//! a few facts read off the document. Holding exactly that is what lets the
//! language server keep one of these per workspace document, re-analyse only
//! the document an edit touched, and fold the map again — so that a label
//! deleted in the editor really is gone, which a merge into a stale index
//! cannot do (ADR-038 §3).
//!
//! It also holds where each of the document's definitions was written, which
//! the index itself must not (`docs/decisions/045-definition-spans.md`): the
//! language server keeps no closed document's AST, so this is the one place
//! a definition's line survives for it.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Document, SourceFormat, SourceMap};
use rinx_index::{DefinitionSites, ProjectIndex};

use super::document_index::analyze_with_sites;
use super::markdown_links::MarkdownLinks;

/// The field a document starts with to say no toctree has to reach it.
const ORPHAN_FIELD: &str = "orphan";

/// What one document contributes to the project index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentAnalysis {
    /// The document's own index fragment, as [`analyze`] builds it.
    pub(crate) index: ProjectIndex,
    /// Whether the document opens with `:orphan:`.
    pub(crate) orphan: bool,
    /// The files in the format of a page whose text the document includes.
    pub(crate) included_pages: BTreeSet<String>,
    /// The fingerprint of the entity schema the document was parsed against.
    pub(crate) entity_schema_hash: Option<String>,
    /// What the document's Markdown links name in other files.
    pub(crate) markdown_links: MarkdownLinks,
    /// Where each definition `index` names was written. Read by no global
    /// phase, so no fold can make a line part of the project's index.
    sites: DefinitionSites,
}

impl DocumentAnalysis {
    /// The analysis of `doc`. Its definition sites name each definition's
    /// own characters only when given the `source_map` of the parse — which
    /// a build, holding a document read from a `.ast`, does not have, and
    /// does not need: no build phase reads a site.
    #[must_use]
    pub fn of(doc: &Document, source_map: Option<&SourceMap>) -> Self {
        let (mut index, sites) = analyze_with_sites(doc, source_map);
        index.site_module.clone_from(&doc.site_module);
        Self {
            index,
            orphan: doc.metadata.contains_key(ORPHAN_FIELD),
            included_pages: included_pages(doc),
            entity_schema_hash: doc.entity_schema_hash.clone(),
            markdown_links: MarkdownLinks::of(doc),
            sites,
        }
    }

    /// The analysis with `pages` as the documents whose text it includes, for a
    /// parse whose loader names a file otherwise than the project names its
    /// documents.
    #[must_use]
    pub fn with_included_pages(mut self, pages: BTreeSet<String>) -> Self {
        self.included_pages = pages;
        self
    }

    /// Where each definition of the document was written, by what the index
    /// names it.
    #[must_use]
    pub fn definition_sites(&self) -> &DefinitionSites {
        &self.sites
    }

    /// The document's own index fragment: what it defines and how each is
    /// titled or spelled, before any fold — so a name two documents define is
    /// still here, where the fold keeps it in neither.
    #[must_use]
    pub fn index_fragment(&self) -> &ProjectIndex {
        &self.index
    }

    /// Whether `other` contributes to a fold exactly what this does — equal
    /// but, perhaps, for where its definitions were written, which no fold
    /// reads. A document whose lines only moved folds into the same index.
    #[must_use]
    pub fn folds_like(&self, other: &Self) -> bool {
        self.index == other.index
            && self.orphan == other.orphan
            && self.included_pages == other.included_pages
            && self.entity_schema_hash == other.entity_schema_hash
            && self.markdown_links == other.markdown_links
    }
}

/// The documents that no toctree has to list: those marked `:orphan:`, and those
/// whose text another one includes.
pub(crate) fn documents_needing_no_toctree(
    analyses: &BTreeMap<String, DocumentAnalysis>,
) -> BTreeSet<&str> {
    let orphans = analyses.iter().filter(|(_, analysis)| analysis.orphan);
    let included = analyses
        .values()
        .flat_map(|analysis| &analysis.included_pages);
    orphans
        .map(|(path, _)| path)
        .chain(included)
        .map(String::as_str)
        .collect()
}

/// The files that `doc` includes, directly or not, and that may be pages of
/// their own by their names.
fn included_pages(doc: &Document) -> BTreeSet<String> {
    let files = doc.source_files.iter();
    files
        .filter(|path| SourceFormat::of_path(path).is_some())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze;
    use rinx_ast::{InlineNode, Node, Position, SectionId, Span};
    use rinx_index::DefinitionKey;

    #[test]
    fn test_of_carries_the_index_fragment_and_the_orphan_flag() {
        // Given
        let mut doc = Document::new(
            "notes.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Notes".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        doc.metadata.insert(ORPHAN_FIELD.to_string(), String::new());

        // When
        let analysis = DocumentAnalysis::of(&doc, None);

        // Then
        assert!(analysis.orphan);
        assert_eq!(analysis.index, analyze(&doc));
        assert_eq!(analysis.entity_schema_hash, None);
    }

    #[test]
    fn test_of_carries_where_each_definition_was_written() {
        // Given
        let (doc, map) = noted(1);

        // When
        let analysis = DocumentAnalysis::of(&doc, Some(&map));

        // Then
        let site = analysis
            .definition_sites()
            .get(&DefinitionKey::Section(SectionId::from_title("Notes")));
        assert_eq!(site.map(|site| site.start), Some(Position::new(1, 1)));
    }

    #[test]
    fn test_index_fragment_is_the_documents_own_index() {
        // Given
        let (doc, _) = noted(1);

        // When
        let analysis = DocumentAnalysis::of(&doc, None);

        // Then
        assert_eq!(analysis.index_fragment(), &analyze(&doc));
    }

    /// A document titled `Notes`, and the source map recording the title on
    /// `line`.
    fn noted(line: u32) -> (Document, SourceMap) {
        let mut map = SourceMap::default();
        let title =
            map.record_block_lines(Span::new(Position::new(line, 1), Position::new(line, 6)));
        let doc = Document::new(
            "notes.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Notes".to_string())],
                block: Some(title),
                classes: Vec::new(),
            }],
        );
        (doc, map)
    }

    /// The analysis of [`noted`]'s document, with its source map.
    fn noted_analysis(line: u32) -> DocumentAnalysis {
        let (doc, map) = noted(line);
        DocumentAnalysis::of(&doc, Some(&map))
    }

    #[test]
    fn test_folds_like_ignores_where_the_definitions_were_written() {
        // Given
        let (original, moved) = (noted_analysis(1), noted_analysis(4));

        // When / Then
        assert_ne!(original, moved);
        assert!(original.folds_like(&moved));
    }

    #[test]
    fn test_included_pages_are_the_files_named_as_pages_are() {
        // Given
        let (plain, _) = noted(1);
        let (mut including, _) = noted(1);
        including.source_files = ["b.md", "a.rst", "part.txt"].map(str::to_string).to_vec();

        // When
        let analysis = DocumentAnalysis::of(&including, None);

        // Then
        let expected = ["a.rst", "b.md"].map(str::to_string);
        assert_eq!(analysis.included_pages, BTreeSet::from(expected));
        assert!(!analysis.folds_like(&DocumentAnalysis::of(&plain, None)));
    }

    #[test]
    fn test_documents_needing_no_toctree_are_orphans_and_included_ones() {
        // Given
        let mut orphan = Document::new("orphan.rst".to_string(), vec![]);
        orphan
            .metadata
            .insert(ORPHAN_FIELD.to_string(), String::new());
        let mut including = Document::new("a.rst".to_string(), vec![]);
        including.source_files = vec!["part.md".to_string()];
        let part = Document::new("part.md".to_string(), vec![]);
        let analyses = [orphan, including, part]
            .map(|doc| (doc.path.clone(), DocumentAnalysis::of(&doc, None)))
            .into();

        // When
        let exempt = documents_needing_no_toctree(&analyses);

        // Then
        assert_eq!(exempt, BTreeSet::from(["orphan.rst", "part.md"]));
    }

    #[test]
    fn test_with_included_pages_replaces_the_files_the_parse_named() {
        // Given
        let (mut including, _) = noted(1);
        including.source_files = vec!["/work/a.rst".to_string()];
        let pages = BTreeSet::from(["a.rst".to_string()]);

        // When
        let analysis = DocumentAnalysis::of(&including, None).with_included_pages(pages.clone());

        // Then
        assert_eq!(analysis.included_pages, pages);
    }

    #[test]
    fn test_folds_like_tells_apart_what_a_fold_reads() {
        // Given
        let (mut orphan, _) = noted(1);
        orphan
            .metadata
            .insert(ORPHAN_FIELD.to_string(), String::new());
        let retitled = Document::new(
            "notes.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Diary".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let original = noted_analysis(1);

        // When / Then
        assert!(!original.folds_like(&DocumentAnalysis::of(&orphan, None)));
        assert!(!original.folds_like(&DocumentAnalysis::of(&retitled, None)));
    }

    #[test]
    fn test_folds_like_tells_apart_what_markdown_links_name() {
        // Given
        let linking = |path: &str| {
            let link = rinx_ast::MarkdownLink {
                text: Vec::new(),
                target: rinx_ast::MarkdownTarget::Path(rinx_ast::FragmentedPath::new(path)),
                title: None,
                span: None,
                classes: Vec::new(),
            };
            let text = vec![InlineNode::MarkdownLink(Box::new(link))];
            let doc = Document::new("a.md".to_string(), vec![Node::paragraph(text)]);
            DocumentAnalysis::of(&doc, None)
        };

        // When / Then
        assert!(linking("one.txt").folds_like(&linking("one.txt")));
        assert!(!linking("one.txt").folds_like(&linking("two.txt")));
    }

    #[test]
    fn test_of_is_not_an_orphan_without_the_field() {
        // Given
        let doc = Document::new("index.rst".to_string(), Vec::new());

        // When / Then
        assert!(!DocumentAnalysis::of(&doc, None).orphan);
    }
}
