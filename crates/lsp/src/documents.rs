//! The text of every document open in the editor.
//!
//! Kept in memory because an open buffer is the truth: what the author sees,
//! saved or not, is what gets diagnosed. Synchronisation is whole-document
//! (`TextDocumentSyncKind::FULL`), so a change simply replaces the text.
//!
//! An open document is also found by its filesystem path, because that is how
//! an `.. include::` names it: the overlay loader in `files` asks for the
//! buffer behind the path it resolved.

use lsp_types::Uri;
use rinx_ast::SourceFormat;
use rinx_parser::without_byte_order_mark;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::uri::file_path;

/// One open document: its latest text and the version the client gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDocument {
    pub version: i32,
    /// Its text, without a byte order mark.
    pub text: String,
    /// Whether the client sent the text with a byte order mark, so that it
    /// counts a column for it.
    has_mark: bool,
    /// Whether it is Markdown: by the language the client says it has, or by
    /// its name.
    pub is_markdown: bool,
}

/// The language id of Markdown in the protocol.
const MARKDOWN_LANGUAGE: &str = "markdown";

/// The documents currently open, by URI.
#[derive(Debug, Clone, Default)]
pub struct DocumentStore {
    documents: HashMap<Uri, OpenDocument>,
    /// The URI of every open document that is a file on this machine.
    by_path: HashMap<PathBuf, Uri>,
}

impl DocumentStore {
    /// Records `uri` as open with `text` at `version`.
    pub fn open(&mut self, uri: Uri, version: i32, mut text: String) {
        if let Some(path) = file_path(&uri) {
            self.by_path.insert(path, uri.clone());
        }
        let is_markdown = self.get(&uri).is_some_and(|open| open.is_markdown)
            || SourceFormat::of_path(uri.path().as_str()) == Some(SourceFormat::Markdown);
        let has_mark = without_byte_order_mark(&text).len() < text.len();
        if has_mark {
            text.remove(0);
        }
        let document = OpenDocument {
            version,
            text,
            has_mark,
            is_markdown,
        };
        self.documents.insert(uri, document);
    }

    /// Records `uri` as [`Self::open`] does, in the language the client calls
    /// `language_id`.
    pub fn open_in(&mut self, uri: &Uri, version: i32, text: String, language_id: &str) {
        self.open(uri.clone(), version, text);
        if let Some(document) = self.documents.get_mut(uri) {
            document.is_markdown |= language_id == MARKDOWN_LANGUAGE;
        }
    }

    /// Replaces the text of `uri` with `text` at `version`.
    ///
    /// A change for a document never opened is recorded as an open, rather
    /// than dropped: the client is the authority on what is open, and losing
    /// its text would leave the document undiagnosed until it is reopened.
    pub fn replace(&mut self, uri: Uri, version: i32, text: String) {
        self.open(uri, version, text);
    }

    /// Forgets `uri`.
    pub fn close(&mut self, uri: &Uri) {
        if let Some(path) = file_path(uri) {
            self.by_path.remove(&path);
        }
        self.documents.remove(uri);
    }

    /// The open document at `uri`, if any.
    #[must_use]
    pub fn get(&self, uri: &Uri) -> Option<&OpenDocument> {
        self.documents.get(uri)
    }

    /// Whether any document was sent with a byte order mark.
    #[must_use]
    pub fn has_any_mark(&self) -> bool {
        self.documents.values().any(|open| open.has_mark)
    }

    /// Whether the document at `uri`, however that is spelled, is open and was
    /// sent with a byte order mark.
    #[must_use]
    pub fn has_mark(&self, uri: &Uri) -> bool {
        let by_path = || self.get_by_path(&file_path(uri)?);
        self.get(uri)
            .or_else(by_path)
            .is_some_and(|open| open.has_mark)
    }

    /// Every open document's URI.
    pub fn uris(&self) -> impl Iterator<Item = &Uri> {
        self.documents.keys()
    }

    /// The URI under which the file at `path` is open, if it is.
    #[must_use]
    pub fn uri_of(&self, path: &Path) -> Option<&Uri> {
        self.by_path.get(path)
    }

    /// The open document whose file is at `path`, if any.
    #[must_use]
    pub fn get_by_path(&self, path: &Path) -> Option<&OpenDocument> {
        self.uri_of(path).and_then(|uri| self.get(uri))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri() -> Uri {
        "file:///docs/index.rst".parse().expect("valid uri")
    }

    #[test]
    fn test_open_records_text_and_version() {
        // Given
        let mut store = DocumentStore::default();

        // When
        store.open(uri(), 1, "Title\n".to_string());

        // Then
        assert_eq!(
            store.get(&uri()),
            Some(&OpenDocument {
                version: 1,
                text: "Title\n".to_string(),
                has_mark: false,
                is_markdown: false,
            })
        );
    }

    #[test]
    fn test_a_byte_order_mark_is_taken_off_and_remembered() {
        // Given
        let mut store = DocumentStore::default();
        let has_mark = |store: &DocumentStore| (store.has_mark(&uri()), store.has_any_mark());

        // When
        store.open(uri(), 1, "\u{feff}Title\n".to_string());

        // Then
        assert_eq!(store.get(&uri()).expect("open").text, "Title\n");
        assert_eq!(has_mark(&store), (true, true));
        let spelled: Uri = "file:///docs/inde%78.rst".parse().expect("valid uri");
        assert!(store.has_mark(&spelled));
        store.replace(uri(), 2, "Title\n".to_string());
        assert_eq!(has_mark(&store), (false, false));
    }

    #[test]
    fn test_a_document_is_markdown_by_its_name_or_language() {
        // Given
        let uri = |name: &str| -> Uri { format!("file:///work/{name}").parse().unwrap() };
        let mut store = DocumentStore::default();

        // When
        store.open(uri("a.md"), 1, String::new());
        store.open_in(&uri("b.markdown"), 1, String::new(), "markdown");
        store.replace(uri("b.markdown"), 2, String::new());
        store.open_in(&uri("c.rst"), 1, String::new(), "restructuredtext");

        // Then
        let is_markdown = |name| store.get(&uri(name)).unwrap().is_markdown;
        assert!(is_markdown("a.md") && is_markdown("b.markdown"));
        assert!(!is_markdown("c.rst"));
    }

    #[test]
    fn test_replace_overwrites_the_text() {
        // Given
        let mut store = DocumentStore::default();
        store.open(uri(), 1, "old\n".to_string());

        // When
        store.replace(uri(), 2, "new\n".to_string());

        // Then
        let document = store.get(&uri()).expect("still open");
        assert_eq!((document.version, document.text.as_str()), (2, "new\n"));
    }

    #[test]
    fn test_replace_of_an_unopened_document_opens_it() {
        // Given
        let mut store = DocumentStore::default();

        // When
        store.replace(uri(), 3, "text\n".to_string());

        // Then
        assert_eq!(store.get(&uri()).map(|document| document.version), Some(3));
    }

    #[test]
    fn test_close_forgets_the_document() {
        // Given
        let mut store = DocumentStore::default();
        store.open(uri(), 1, "text\n".to_string());

        // When
        store.close(&uri());

        // Then
        assert_eq!(store.get(&uri()), None);
        assert_eq!(store.uri_of(Path::new("/docs/index.rst")), None);
    }

    #[test]
    fn test_get_by_path_finds_an_open_file() {
        // Given
        let mut store = DocumentStore::default();
        store.open(
            "file:///docs/a%20b.rst".parse().expect("valid uri"),
            4,
            "text\n".to_string(),
        );

        // When
        let document = store.get_by_path(Path::new("/docs/a b.rst"));

        // Then
        assert_eq!(document.map(|document| document.version), Some(4));
    }

    #[test]
    fn test_get_by_path_ignores_a_document_with_no_file() {
        // Given
        let mut store = DocumentStore::default();
        store.open(
            "untitled:Untitled-1".parse().expect("valid uri"),
            1,
            "text\n".to_string(),
        );

        // When / Then
        assert_eq!(store.get_by_path(Path::new("Untitled-1")), None);
    }
}
