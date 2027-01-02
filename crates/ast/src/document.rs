use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::diagnostic::Diagnostic;
use crate::module_path::SiteModule;
use crate::namespace::Namespace;
use crate::node::Node;
use crate::path_normalization::WrittenIn;
use crate::span::{FileId, Span};
use crate::suppression::Suppression;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub path: String,
    pub nodes: Vec<Node>,
    /// What went wrong while parsing, recorded rather than raised — the
    /// parser degrades bad input and lets the build step decide whether any
    /// of this is fatal.
    ///
    /// The build takes them out before it writes the `.ast`, whose bytes are a
    /// cache key: where each was found moves with the lines above it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// The `.. noqa:` comments this document carries, already resolved to the
    /// line ranges they cover.
    ///
    /// Serialized with the AST because the diagnostics they silence are not
    /// all raised in the same process: a broken link is found at *render*
    /// time, long after the comment that excuses it was parsed.
    #[serde(default)]
    pub suppressions: Vec<Suppression>,
    /// The document-level field list written before the title and any other
    /// content, if any — Sphinx's file-wide metadata.
    ///
    /// Deliberately *not* general field-list support: only the field list at
    /// the head of a document is read, below at most comments and other blocks
    /// that show nothing, values stay raw strings, and nothing renders it. That
    /// is where Sphinx requires `:orphan:` and `:no-search:`, the fields that
    /// currently mean anything, so this is the minimum needed rather than a
    /// half-built version of a construct that deserves its own implementation.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    /// The files whose text was spliced into this document by `.. include::`,
    /// as the rows of a `.. csv-table::`, as a Jinja template or as its
    /// `rst_prolog` or `rst_epilog`, indexed by [`FileId`]. A file that is only
    /// shown, as by `.. literalinclude::`, is not among them.
    ///
    /// [`Self::path`] is deliberately *not* entry zero: a [`Span`] with no
    /// file already means this document, so reserving an id for it would give
    /// the same place two spellings. Empty for the overwhelming majority of
    /// documents, which include nothing.
    ///
    /// Paths are relative to the source root, as [`Self::path`] is, so a
    /// warning can print one without further resolution.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_files: Vec<String>,
    /// The hash of the entity schema this document was parsed against.
    ///
    /// Recorded because the schema reaches the *parse* action, so a library
    /// can be parsed against one schema while the site indexing it uses
    /// another — a build misconfiguration that would otherwise surface as a
    /// cascade of baffling unknown-directive diagnostics rather than as the
    /// one real problem. The index phase compares this against its own and
    /// reports `entity.schema-mismatch`.
    ///
    /// `None` for a document parsed with no schema at all, which is every
    /// document in a project that does not use entities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_schema_hash: Option<String>,
    /// The module whose files are at the source root, which a path may name:
    /// `maindocs:/guide`. Only the build knows it, so it is set beside the schema's
    /// hash.
    #[serde(default, skip_serializing_if = "SiteModule::is_unnamed")]
    pub site_module: SiteModule,
    /// The namespace that the document defines its names in and that its
    /// references start from: its library's. Not written where it has no name.
    #[serde(default, skip_serializing_if = "Namespace::is_unnamed")]
    pub namespace: Namespace,
}

/// The fields of a document's metadata that leave it out of the search,
/// whatever their value: Sphinx's name, and its older one. Names are matched
/// in this case only, as there.
const NO_SEARCH_FIELDS: [&str; 2] = ["no-search", "nosearch"];

impl Document {
    #[must_use]
    pub const fn new(path: String, nodes: Vec<Node>) -> Self {
        Self {
            path,
            nodes,
            diagnostics: Vec::new(),
            suppressions: Vec::new(),
            metadata: BTreeMap::new(),
            source_files: Vec::new(),
            entity_schema_hash: None,
            site_module: SiteModule::Unnamed,
            namespace: Namespace::UNNAMED,
        }
    }

    /// What decides where a path written in this document starts.
    #[must_use]
    pub fn written_in(&self) -> WrittenIn<'_> {
        self.site_module.written_in(&self.path)
    }

    /// Whether the document opens with `:no-search:`, so that a search finds
    /// neither its text nor its titles, only the objects it defines.
    #[must_use]
    pub fn is_left_out_of_search(&self) -> bool {
        NO_SEARCH_FIELDS
            .iter()
            .any(|field| self.metadata.contains_key(*field))
    }

    /// Leaves the document out of the search, as if it opened with
    /// `:no-search:`.
    pub fn leave_out_of_search(&mut self) {
        self.metadata
            .entry(NO_SEARCH_FIELDS[0].to_string())
            .or_default();
    }

    /// The path a [`Span`]'s [`file`](Span::file) names, or this document's own
    /// path when the span carries none.
    ///
    /// The one place an id becomes something a human can read, so every
    /// warning that mentions a position goes through it. An id with no entry
    /// yields `None` rather than a panic: an `.ast` is a file on disk that a
    /// build may have written with a different version of this crate, and a
    /// mangled one should degrade a warning's precision, not abort the render.
    #[must_use]
    pub fn span_path(&self, span: Option<Span>) -> Option<&str> {
        match span.and_then(|span| span.file) {
            None => Some(&self.path),
            Some(file) => self.source_files.get(file.index()).map(String::as_str),
        }
    }

    /// Records `path` as an included file and returns its id, reusing the id
    /// of a path already recorded.
    ///
    /// Deduplicating matters: a document that includes the same fragment in
    /// twenty places must not carry twenty copies of its path, and two spans
    /// in the same fragment must compare equal on their file.
    pub fn intern_source_file(&mut self, path: impl Into<String>) -> FileId {
        let path = path.into();
        let index = self
            .source_files
            .iter()
            .position(|known| known == &path)
            .unwrap_or_else(|| {
                self.source_files.push(path);
                self.source_files.len() - 1
            });
        FileId::new(u32::try_from(index).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline_node::InlineNode;

    #[test]
    fn test_new_creates_document_with_given_nodes() {
        // Given
        let nodes = vec![
            Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Title".to_string())],
                block: None,
                classes: Vec::new(),
            },
            Node::paragraph(vec![InlineNode::Text("Body".to_string())]),
        ];

        // When
        let doc = Document::new("test.rst".to_string(), nodes);

        // Then
        assert_eq!(doc.nodes.len(), 2);
    }

    #[test]
    fn test_is_left_out_of_search_by_a_field_of_either_name_and_any_value() {
        // Given
        let with_field = |field: &str| {
            let mut doc = Document::new("a.rst".to_string(), Vec::new());
            doc.metadata.insert(field.to_string(), "false".to_string());
            doc
        };

        // When / Then — in this case only
        assert!(with_field("no-search").is_left_out_of_search());
        assert!(with_field("nosearch").is_left_out_of_search());
        assert!(!with_field("NoSearch").is_left_out_of_search());
        assert!(!with_field("orphan").is_left_out_of_search());
    }

    #[test]
    fn test_leave_out_of_search_keeps_a_field_the_document_has() {
        // Given
        let mut plain = Document::new("a.rst".to_string(), Vec::new());
        let mut fielded = Document::new("b.rst".to_string(), Vec::new());
        let field = ("no-search".to_string(), "yes".to_string());
        fielded.metadata.extend([field.clone()]);

        // When
        plain.leave_out_of_search();
        fielded.leave_out_of_search();

        // Then
        assert!(plain.is_left_out_of_search());
        assert_eq!(fielded.metadata, BTreeMap::from([field]));
    }

    #[test]
    fn test_a_new_document_includes_nothing() {
        // Given / When
        let document = Document::new("guide.rst".to_string(), Vec::new());

        // Then
        assert!(document.source_files.is_empty());
    }

    #[test]
    fn test_intern_source_file_assigns_ids_in_order() {
        // Given
        let mut document = Document::new("guide.rst".to_string(), Vec::new());

        // When
        let first = document.intern_source_file("shared/params.rst");
        let second = document.intern_source_file("shared/returns.rst");

        // Then
        assert_eq!(first, FileId::new(0));
        assert_eq!(second, FileId::new(1));
        assert_eq!(
            document.source_files,
            vec![
                "shared/params.rst".to_string(),
                "shared/returns.rst".to_string()
            ]
        );
    }

    #[test]
    fn test_intern_source_file_reuses_the_id_of_a_known_path() {
        // Given a fragment already included once
        let mut document = Document::new("guide.rst".to_string(), Vec::new());
        let first = document.intern_source_file("shared/params.rst");

        // When the same fragment is included again
        let again = document.intern_source_file("shared/params.rst");

        // Then — one entry, one id, so spans in it compare equal
        assert_eq!(again, first);
        assert_eq!(document.source_files.len(), 1);
    }

    #[test]
    fn test_span_path_of_a_span_without_a_file_is_the_document() {
        // Given
        let document = Document::new("guide.rst".to_string(), Vec::new());
        let span = Span::whole_line(3, "abc");

        // When / Then
        assert_eq!(document.span_path(Some(span)), Some("guide.rst"));
    }

    #[test]
    fn test_span_path_of_no_span_at_all_is_the_document() {
        // Given a positionless diagnostic's span
        let document = Document::new("guide.rst".to_string(), Vec::new());

        // When / Then — the document is still the right thing to name
        assert_eq!(document.span_path(None), Some("guide.rst"));
    }

    #[test]
    fn test_span_path_of_an_included_span_is_that_file() {
        // Given
        let mut document = Document::new("guide.rst".to_string(), Vec::new());
        let file = document.intern_source_file("shared/params.rst");
        let span = Span::whole_line(3, "abc").with_file(Some(file));

        // When / Then
        assert_eq!(document.span_path(Some(span)), Some("shared/params.rst"));
    }

    #[test]
    fn test_span_path_of_an_unknown_file_id_is_none() {
        // Given an `.ast` whose span names a file its table does not have
        let document = Document::new("guide.rst".to_string(), Vec::new());
        let span = Span::whole_line(3, "abc").with_file(Some(FileId::new(9)));

        // When / Then — a mangled file degrades precision, it does not panic
        assert_eq!(document.span_path(Some(span)), None);
    }

    #[test]
    fn test_serialization_omits_an_empty_source_file_table() {
        // Given a document that includes nothing
        let document = Document::new("guide.rst".to_string(), Vec::new());

        // When
        let json = serde_json::to_string(&document).expect("Failed to serialize");

        // Then — the common case must not grow the `.ast` wire form
        assert!(!json.contains("source_files"), "{json}");
    }

    #[test]
    fn test_serialization_roundtrip_with_included_files() {
        // Given
        let mut document = Document::new("guide.rst".to_string(), Vec::new());
        document.intern_source_file("shared/params.rst");

        // When
        let json = serde_json::to_string(&document).expect("Failed to serialize");
        let deserialized: Document = serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(document, deserialized);
    }
}
