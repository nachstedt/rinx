//! What the Markdown links of a document name in other files, which decides
//! what the project index has to hold for them.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{
    Document, FragmentedPath, InlineNode, MarkdownTarget, RefusedPath, WrittenIn,
    for_each_inline_list, inline_nodes, resolve_from_document,
};
use rinx_index::{LinkedHeading, ProjectIndex};

use super::document_analysis::DocumentAnalysis;

/// The paths that the Markdown links of a document name, from the source root,
/// whether or not there is such a document or file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MarkdownLinks {
    /// Those named together with a place in them, the document itself among
    /// them when a link names one of its own places.
    with_fragment: BTreeSet<String>,
    /// Those that may be a file: a link with `project:` never leads to one, and
    /// one with `path:` needs no answer from the index.
    maybe_files: BTreeSet<String>,
}

impl MarkdownLinks {
    /// What the links of `doc` name.
    pub(crate) fn of(doc: &Document) -> Self {
        let mut links = Self::default();
        for_each_inline_list(&doc.nodes, &mut |inlines| {
            for inline in inline_nodes(inlines) {
                if let InlineNode::MarkdownLink(link) = inline {
                    links.record(&link.target, doc.written_in());
                }
            }
        });
        links
    }

    /// Records what `target`, written in the document `written_in`, names.
    fn record(&mut self, target: &MarkdownTarget, written_in: WrittenIn<'_>) {
        match target {
            MarkdownTarget::Name(_) => {
                self.with_fragment.insert(written_in.doc_path().to_string());
            }
            MarkdownTarget::Document(path) => self.record_fragment(path, written_in),
            MarkdownTarget::Path(path) => {
                self.record_fragment(path, written_in);
                self.maybe_files.insert(linked_path(&path.path, written_in));
            }
            MarkdownTarget::File(_) | MarkdownTarget::Inventory(_) => {}
        }
    }

    /// Records `path` when a place in it is named.
    fn record_fragment(&mut self, path: &FragmentedPath, written_in: WrittenIn<'_>) {
        if path.fragment.is_some() {
            self.with_fragment
                .insert(linked_path(&path.path, written_in));
        }
    }
}

/// The path from the source root that `written` names in the document
/// `written_in`. One that leads above that root starts with `..`, as nothing of
/// the project is called.
fn linked_path(written: &str, written_in: WrittenIn<'_>) -> String {
    resolve_from_document(written, written_in)
        .unwrap_or_else(RefusedPath::into_path)
        .to_string_lossy()
        .into_owned()
}

/// The title heading of each document among `analyses` that a Markdown link
/// names a place in, for [`ProjectIndex::title_headings`].
pub(super) fn linked_title_headings(
    analyses: &BTreeMap<String, DocumentAnalysis>,
) -> BTreeMap<String, LinkedHeading> {
    analyses
        .values()
        .flat_map(|analysis| &analysis.markdown_links.with_fragment)
        .filter_map(|path| {
            let heading = analyses.get(path)?.index.title_headings.get(path)?;
            Some((path.clone(), heading.clone()))
        })
        .collect()
}

/// The paths that Markdown links of `analyses` name and that are no document of
/// `index`, so that each may be a file.
pub(super) fn maybe_linked_files(
    analyses: &BTreeMap<String, DocumentAnalysis>,
    index: &ProjectIndex,
) -> BTreeSet<String> {
    analyses
        .values()
        .flat_map(|analysis| &analysis.markdown_links.maybe_files)
        .filter(|path| index.find_document(path).is_none())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{InventoryFilter, MarkdownLink, Node};

    /// The document at `path` whose text links to `targets`.
    fn linking(path: &str, targets: Vec<MarkdownTarget>) -> Document {
        let links = targets
            .into_iter()
            .map(|target| {
                InlineNode::MarkdownLink(Box::new(MarkdownLink {
                    text: Vec::new(),
                    target,
                    title: None,
                    span: None,
                    classes: Vec::new(),
                }))
            })
            .collect();
        Document::new(
            path.to_string(),
            vec![Node::paragraph(vec![InlineNode::Emphasis(links)])],
        )
    }

    /// Every kind of target, as the document at `a/page.md` may write it.
    fn every_target() -> Vec<MarkdownTarget> {
        vec![
            MarkdownTarget::Name("name".to_string()),
            MarkdownTarget::Document(FragmentedPath::new("../b.md#there")),
            MarkdownTarget::Document(FragmentedPath::new("whole.md")),
            MarkdownTarget::Path(FragmentedPath::new("/c.md#there")),
            MarkdownTarget::Path(FragmentedPath::new("notes.txt")),
            MarkdownTarget::File("other.txt".to_string()),
            MarkdownTarget::Inventory(InventoryFilter::new("py", "f")),
        ]
    }

    /// The analyses of `docs`, by path.
    fn analyses_of(docs: &[Document]) -> BTreeMap<String, DocumentAnalysis> {
        docs.iter()
            .map(|doc| (doc.path.clone(), DocumentAnalysis::of(doc, None)))
            .collect()
    }

    #[test]
    fn test_markdown_links_record_the_paths_named_from_the_source_root() {
        // Given
        let doc = linking("a/page.md", every_target());

        // When
        let links = MarkdownLinks::of(&doc);

        // Then
        assert_eq!(
            links.with_fragment,
            ["a/page.md", "b.md", "c.md"].map(String::from).into()
        );
        assert_eq!(
            links.maybe_files,
            ["a/notes.txt", "c.md"].map(String::from).into()
        );
    }

    #[test]
    fn test_linked_path_resolves_as_a_document_writes_it() {
        // Given
        let cases = [
            ("b.txt", "a/b.txt"),
            ("../b.txt", "b.txt"),
            ("/b.txt", "b.txt"),
            ("", "a"),
        ];

        // When / Then
        for (written, path) in cases {
            assert_eq!(
                linked_path(written, WrittenIn::new("a/page.md", None)),
                path
            );
        }
    }

    #[test]
    fn test_linked_title_headings_holds_only_those_a_link_asks_for() {
        // Given
        let titled = |path: &str| {
            let heading = Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text(format!("Title of {path}"))],
                block: None,
                classes: Vec::new(),
            };
            Document::new(path.to_string(), vec![heading])
        };
        let analyses = analyses_of(&[
            linking("a/page.md", every_target()),
            titled("b.md"),
            titled("a/whole.md"),
        ]);

        // When
        let headings = linked_title_headings(&analyses);

        // Then
        let expected = LinkedHeading {
            id: "title-of-b-md".to_string(),
            title: "Title of b.md".to_string(),
        };
        assert_eq!(headings, [("b.md".to_string(), expected)].into());
    }

    #[test]
    fn test_maybe_linked_files_leaves_documents_out() {
        // Given
        let analyses = analyses_of(&[linking("a/page.md", every_target())]);
        let mut index = ProjectIndex::default();
        index.documents.insert("c.md".to_string());

        // When
        let files = maybe_linked_files(&analyses, &index);

        // Then
        assert_eq!(files, ["a/notes.txt".to_string()].into());
    }
}
